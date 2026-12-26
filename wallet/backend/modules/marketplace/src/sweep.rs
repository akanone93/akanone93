// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The jobs that ask again: points taken back and redemptions without an answer, and
//! marketing that has not arrived. The longest untried comes first.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{OfferId, PartyId};
use kit_money::Money;

use crate::queries::{EndMarketing, FinishTake, StartMarketing, StartRedemptions, StartTakes};
use crate::rewards::{currency_of, movement_of, party_of};
use crate::{Fault, MarketModule, RewardAsk, RewardKind, Sent};

/// Rows of one run of a job.
const BATCH: i64 = 100;

/// A redemption to ask again: movement, person, points currency, points, currency, value,
/// target and offer.
type Held = (
    String,
    String,
    String,
    i64,
    String,
    i64,
    String,
    Option<String>,
);

impl MarketModule {
    /// Asks again for the bookings of points taken back. Says how many there were and
    /// whether one got no answer.
    pub(crate) async fn send_takes(&self, ctx: &mut Context) -> Result<(usize, bool), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.payBenefits",
            "start_takes",
            Moment::BeforeChange,
        ));
        let rows = ctx
            .transaction_boxed(Cause::job("market.payBenefits"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<StartTakes>((BATCH,)).await?) })
            })
            .await?;
        let count = rows.len();
        let mut silent = false;
        for (movement, party, currency, points) in rows {
            let ask = RewardAsk {
                movement: movement_of(&movement)?,
                kind: RewardKind::PointsRedeem,
                party: party_of(&party)?,
                shop: None,
                money: None,
                points: Some(Money::new(currency_of(&currency)?, points)),
            };
            self.boundaries.step_boundary(Boundary::new(
                "market.payBenefits",
                "take",
                Moment::BeforeSending,
            ));
            match self.outside.reward(&ask).await {
                Err(_) => silent = true,
                Ok(Sent::Accepted) => {}
                Ok(Sent::Refused(_)) => {
                    self.boundaries.step_boundary(Boundary::new(
                        "market.payBenefits",
                        "take_refused",
                        Moment::BeforeChange,
                    ));
                    ctx.transaction_boxed(Cause::job("market.payBenefits"), |tx| {
                        let movement = &movement;
                        Box::pin(async move {
                            tx.optional::<FinishTake>((movement, false)).await?;
                            Ok::<_, Fault>(())
                        })
                    })
                    .await?;
                    self.alert_refused(ctx, "points_take_refused", &movement)
                        .await?;
                }
            }
        }
        Ok((count, silent))
    }

    /// Asks again for redemptions without an answer, so that no points stay held only because
    /// the customer does not repeat.
    pub(crate) async fn send_redemptions(&self, ctx: &mut Context) -> Result<(usize, bool), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.payBenefits",
            "start_redemptions",
            Moment::BeforeChange,
        ));
        let rows = ctx
            .transaction_boxed(Cause::job("market.payBenefits"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<StartRedemptions>((BATCH,)).await?) })
            })
            .await?;
        let count = rows.len();
        let mut silent = false;
        for row in rows {
            silent |= !self.send_redemption(ctx, row).await?;
        }
        Ok((count, silent))
    }

    /// `false` when no answer came.
    async fn send_redemption(&self, ctx: &mut Context, row: Held) -> Result<bool, Fault> {
        let (movement, party, points_currency, points, currency, value, target, offer) = row;
        let coupon = target == "coupon";
        let ask = RewardAsk {
            movement: movement_of(&movement)?,
            kind: RewardKind::PointsRedeem,
            party: party_of(&party)?,
            shop: None,
            money: (!coupon)
                .then(|| currency_of(&currency).map(|c| Money::new(c, value)))
                .transpose()?,
            points: Some(Money::new(currency_of(&points_currency)?, points)),
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.payBenefits",
            "redeem",
            Moment::BeforeSending,
        ));
        match self.outside.reward(&ask).await {
            Err(_) => return Ok(false),
            Ok(Sent::Refused(_)) => {
                self.boundaries.step_boundary(Boundary::new(
                    "market.payBenefits",
                    "restore",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::job("market.payBenefits"), |tx| {
                    let movement = &movement;
                    Box::pin(async move { self.finish_redemption(tx, movement, false).await })
                })
                .await?;
            }
            Ok(Sent::Accepted) => {
                if let Some(offer) = offer {
                    let id = OfferId::parse(&offer).map_err(|_| Fault::Damaged("offer"))?;
                    let (code, _) = self
                        .single_code("market.payBenefits", &offer, ask.movement)
                        .await?;
                    self.boundaries.step_boundary(Boundary::new(
                        "market.payBenefits",
                        "hand_code",
                        Moment::BeforeSending,
                    ));
                    if self.outside.hand_code(ask.party, id, &code).await.is_err() {
                        return Ok(false);
                    }
                }
                self.answered(ctx, "market.payBenefits", ask.movement)
                    .await?;
            }
        }
        Ok(true)
    }

    /// Sends the marketing that waits, each try after a new `consent.Check`, at most as often
    /// as the setting says (`MKT-076`). Returns how many arrived.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn send_marketing(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let max = i64::from(self.settings.marketing_tries);
        self.boundaries.step_boundary(Boundary::new(
            "market.sendMarketing",
            "start",
            Moment::BeforeChange,
        ));
        let rows = ctx
            .transaction_boxed(Cause::job("market.sendMarketing"), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.all::<StartMarketing>((BATCH, max)).await?) },
                )
            })
            .await?;
        let mut sent = 0_usize;
        for (offer, party, running) in rows {
            let person = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            let id = OfferId::parse(&offer).map_err(|_| Fault::Damaged("offer"))?;
            let consent = if running {
                self.boundaries.step_boundary(Boundary::new(
                    "market.sendMarketing",
                    "consent",
                    Moment::BeforeSending,
                ));
                self.outside.may_market(person).await
            } else {
                Ok(false)
            };
            let state = match consent {
                Err(_) => continue,
                Ok(false) => "dropped",
                Ok(true) => {
                    self.boundaries.step_boundary(Boundary::new(
                        "market.sendMarketing",
                        "send",
                        Moment::BeforeSending,
                    ));
                    if self.outside.market(person, id).await.is_err() {
                        continue;
                    }
                    sent = sent.saturating_add(1);
                    "sent"
                }
            };
            self.boundaries.step_boundary(Boundary::new(
                "market.sendMarketing",
                "close",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::job("market.sendMarketing"), |tx| {
                let (offer, party) = (&offer, &party);
                Box::pin(async move {
                    tx.run::<EndMarketing>((offer, party, state)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(sent)
    }
}
