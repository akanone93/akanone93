// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Referrals (`MKT-110` to `MKT-114`). The module sends nothing in the customer's name: it
//! hands out a code. The rewards are benefits of the running offer for the movement type
//! `referral`, so that budget, hold, refunds and payment are those of every benefit.

use kit_contract::{Admitted, Token, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId};

use crate::module::session_party;
use crate::once::Once;
use crate::queries::{
    CloseReferrals, DueReferrals, LinkReferee, MakeReferralLink, QualifyReferral, RefuseReferral,
    RewardReferral,
};
use crate::rewards::party_of;
use crate::{
    Completed, CreateReferralRequest, CreateReferralResponse, Fault, MarketError, MarketEvent,
    MarketModule, MarketReferralCompleted, MarketReferralRefused, Tie, op,
};

/// Rows of one run of the job.
const BATCH: i64 = 100;

/// The movement type under which an offer says what a referral gives.
pub(crate) const REFERRAL: &str = "referral";

fn reason(tie: Tie) -> &'static str {
    match tie {
        Tie::Device => "referral.device",
        Tie::Document => "referral.document",
        Tie::Account => "referral.account",
        Tie::PhoneHistory => "referral.phone",
        Tie::CustomerBefore => "referral.customer",
    }
}

async fn refused(tx: &mut Tx<'_>, id: &str, why: &str) -> Result<(), Fault> {
    let event = MarketEvent::ReferralRefused(MarketReferralRefused {
        referral_id: UuidText::parse(id).map_err(|_| Fault::Damaged("referral"))?,
        reason_code: crate::ports::code(why).ok_or(Fault::Damaged("reason"))?,
    });
    kit_events::write(tx, id, &event).await?;
    Ok(())
}

impl MarketModule {
    /// The personal link of a customer: made at the first call, the same ever after.
    pub(crate) async fn referral(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CreateReferral>,
        request: &CreateReferralRequest,
    ) -> Result<CreateReferralResponse, Fault> {
        let person = session_party(admitted)?.to_string();
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let mut bytes = [0_u8; 8];
        self.random.fill(&mut bytes);
        let new = format!("{:016x}", u64::from_be_bytes(bytes));
        let row = tx.optional::<MakeReferralLink>((&person, &new)).await?;
        let code = row.and_then(|row| row.0);
        let code = code.ok_or(MarketError::ReferralNotEligible)?;
        let answer = CreateReferralResponse {
            link_code: Token::parse(&code).map_err(|_| Fault::Damaged("code"))?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Takes the registration of a person through a link (`MKT-110`): a new person is linked
    /// once, to the first link used; a repeat changes nothing.
    ///
    /// # Errors
    /// `WLT-2224` for a customer from before, an own or unknown link and where `parties`
    /// does not say that the person is new; those of the database.
    pub async fn registered_through(
        &self,
        ctx: &mut Context,
        referee: PartyId,
        link: &Token,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.registeredThrough",
            "newcomer",
            Moment::BeforeSending,
        ));
        if self.outside.newcomer(referee).await? != Some(true) {
            return Err(MarketError::ReferralNotEligible.into());
        }
        let (shared, new_person) = (link.as_str().to_owned(), referee.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "market.registeredThrough",
            "link",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.registeredThrough"), |tx| {
            let (shared, new_person) = (&shared, &new_person);
            Box::pin(async move {
                let row = tx.optional::<LinkReferee>((shared, new_person)).await?;
                match row {
                    Some((said,)) if said == "OK" => Ok::<_, Fault>(()),
                    _ => Err(MarketError::ReferralNotEligible.into()),
                }
            })
        })
        .await
    }

    /// Counts a completed movement as the first real use of a referred person, if it is one.
    pub(crate) async fn qualify(&self, ctx: &mut Context, done: &Completed) -> Result<(), Fault> {
        let Some(min) = self.settings.referral_min_amount else {
            return Ok(());
        };
        let (payer, movement) = (done.payer.to_string(), done.movement.to_string());
        let paid_to = done.payee.map(|p| p.to_string());
        let at = done.at.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.movementCompleted",
            "qualify",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.movementCompleted"), |tx| {
            let (payer, movement, paid_to, at) = (&payer, &movement, &paid_to, &at);
            Box::pin(async move {
                let params = (
                    &**payer,
                    paid_to.as_deref(),
                    &**movement,
                    done.amount.minor_units(),
                    done.amount.currency().code(),
                    min.minor_units(),
                    min.currency().code(),
                    i64::from(self.settings.referral_window_days),
                    &**at,
                );
                tx.optional::<QualifyReferral>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Ends referrals whose window has passed, checks those that qualified, reserves both
    /// rewards or records why not, and closes those whose rewards have ended (`MKT-112`,
    /// `MKT-114`). Without an answer from `parties` nothing is rewarded. Returns how many
    /// were rewarded in this run.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn settle_referrals(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let days = i64::from(self.settings.referral_window_days);
        self.boundaries.step_boundary(Boundary::new(
            "market.settleReferrals",
            "due",
            Moment::BeforeChange,
        ));
        let due = ctx
            .transaction_boxed(Cause::job("market.settleReferrals"), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.all::<DueReferrals>((days, BATCH)).await?) },
                )
            })
            .await?;
        for (id, referrer, referee) in due {
            self.check_referral(ctx, &id, party_of(&referrer)?, party_of(&referee)?)
                .await?;
        }
        self.close_referrals(ctx).await
    }

    async fn check_referral(
        &self,
        ctx: &mut Context,
        id: &str,
        referrer: PartyId,
        referee: PartyId,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.settleReferrals",
            "ties",
            Moment::BeforeSending,
        ));
        let Ok(Some(ties)) = self.outside.ties(referrer, referee).await else {
            return Ok(());
        };
        let tie = ties.first().copied().map(reason);
        let first = MovementId::new(&*self.clock, &*self.random).to_string();
        let second = MovementId::new(&*self.clock, &*self.random).to_string();
        let max = i64::from(self.settings.referral_max);
        self.boundaries.step_boundary(Boundary::new(
            "market.settleReferrals",
            "reward",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.settleReferrals"), |tx| {
            let (first, second) = (&first, &second);
            Box::pin(async move {
                let why = if let Some(tie) = tie {
                    Some(tie)
                } else {
                    let params = (id, &**first, &**second, max);
                    let said = tx.optional::<RewardReferral>(params).await?;
                    match said.ok_or(Fault::Damaged("referral"))?.0.as_str() {
                        "LIMIT" => Some("referral.limit"),
                        "REVERSED" => Some("referral.reversed"),
                        _ => None,
                    }
                };
                if let Some(why) = why {
                    let said = tx.optional::<RefuseReferral>((id, why)).await?;
                    if said.is_some_and(|row| row.0) {
                        refused(tx, id, why).await?;
                    }
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn close_referrals(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.settleReferrals",
            "close",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.settleReferrals"), |tx| {
            Box::pin(async move {
                let mut rewarded = 0_usize;
                for (id, referrer, referee, state) in tx.all::<CloseReferrals>((BATCH,)).await? {
                    if state == "rewarded" {
                        rewarded = rewarded.saturating_add(1);
                        let event = MarketEvent::ReferralCompleted(MarketReferralCompleted {
                            referrer_id: party_of(&referrer)?,
                            referee_id: party_of(&referee)?,
                        });
                        kit_events::write(tx, &referrer, &event).await?;
                    } else {
                        refused(tx, &id, "referral.reversed").await?;
                    }
                }
                Ok::<_, Fault>(rewarded)
            })
        })
        .await
    }
}
