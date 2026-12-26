// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Grants (`MKT-071` to `MKT-075`): what `movement` tells becomes a benefit that the database
//! reserves, holds and, after the hold, asks `movement` to pay. This module moves no money.

use kit_contract::{Code, Token};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, OfferId, PartyId, ShopId};
use kit_money::{Currency, Money};

use crate::queries::{
    AnyOffer, FinishReward, GrantBenefits, IssueCoupons, LinkMirror, LinkSource, MatchingOffers,
    StartRewards,
};
use crate::referrals::REFERRAL;
use crate::{
    Alert, Fault, MarketBenefitGranted, MarketEvent, MarketModule, MarketPointsEarned, Profile,
    RewardAsk, RewardKind, Sent,
};

/// Rows of one run of the job.
const BATCH: i64 = 100;

/// Offers that one completed movement is weighed against; more is told to staff.
const MOST_OFFERS: usize = 200;

/// A movement that `movement` has completed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completed {
    /// The movement.
    pub movement: MovementId,
    /// Its type.
    pub kind: Code,
    /// Who paid.
    pub payer: PartyId,
    /// What was paid.
    pub amount: Money,
    /// The fee that was paid, in the same currency.
    pub fee: Money,
    /// When it was completed.
    pub at: Instant,
    /// Who was paid, if that is a party.
    pub payee: Option<PartyId>,
}

/// `movement.linked`: a refund, reversal or return of an earlier movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Linked {
    /// The source.
    pub source: MovementId,
    /// The movement that gives back, under which it counts once.
    pub link: MovementId,
    /// How much it gives back.
    pub amount: Money,
}

/// A benefit to be asked for: movement, kind, person, shop, currency and amount.
type Due = (String, String, String, Option<String>, String, i64);

/// What one completed movement gave.
struct Given {
    refused: Vec<String>,
    codes: Vec<(String, Token)>,
}

impl MarketModule {
    /// Grants what the offers give for a completed movement, once however often it is told
    /// (`MKT-073`).
    ///
    /// # Errors
    /// Those of the database, and when `parties`, the key service or the host does not answer;
    /// the event is then delivered again.
    pub async fn movement_completed(
        &self,
        ctx: &mut Context,
        done: &Completed,
    ) -> Result<(), Fault> {
        if done.fee.currency() != done.amount.currency() {
            return Err(Fault::invalid("fee"));
        }
        // No movement has the type that stands for a referral in an offer.
        if done.kind.as_str() == REFERRAL {
            return Err(Fault::invalid("kind"));
        }
        self.qualify(ctx, done).await?;
        let (kind, at) = (done.kind.as_str().to_owned(), done.at.to_string());
        let currency = done.amount.currency().code();
        let any = ctx
            .read_boxed(|rx| {
                let (kind, at) = (&kind, &at);
                Box::pin(async move { rx.optional::<AnyOffer>((kind, at, currency)).await })
            })
            .await?;
        if !any.is_some_and(|row| row.0) {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "market.movementCompleted",
            "audience",
            Moment::BeforeSending,
        ));
        let profile = self.outside.audience_of(done.payer).await?;
        let profile = profile.unwrap_or_default();
        let mut offers = matching(ctx, done, &profile).await?;
        let cut = offers.len() > MOST_OFFERS;
        offers.truncate(MOST_OFFERS);
        if cut {
            self.alert_cut(ctx, &kind).await?;
        }
        let given = self.give(ctx, done, &offers, &profile).await?;
        for offer in &given.refused {
            let offer = OfferId::parse(offer).map_err(|_| Fault::Damaged("offer"))?;
            self.boundaries.step_boundary(Boundary::new(
                "market.movementCompleted",
                "not_granted",
                Moment::BeforeSending,
            ));
            self.outside.not_granted(done.payer, offer).await?;
        }
        for (offer, code) in &given.codes {
            let offer = OfferId::parse(offer).map_err(|_| Fault::Damaged("offer"))?;
            self.boundaries.step_boundary(Boundary::new(
                "market.movementCompleted",
                "hand_code",
                Moment::BeforeSending,
            ));
            self.outside.hand_code(done.payer, offer, code).await?;
        }
        Ok(())
    }

    async fn alert_cut(&self, ctx: &mut Context, kind: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.movementCompleted",
            "offers_cut",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.movementCompleted"), |tx| {
            Box::pin(async move {
                let alert = Alert {
                    reason: "offers_cut",
                    subject: kind.to_owned(),
                };
                self.company.alert(tx, alert).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// A single code of an offer for a source: the same at every delivery, unknown to all who
    /// do not have the key.
    pub(crate) async fn single_code(
        &self,
        operation: &'static str,
        offer: &str,
        source: MovementId,
    ) -> Result<(Token, String), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(operation, "code_hash", Moment::BeforeSending));
        let seed = format!("code|{offer}|{source}");
        let seed = self.outside.keyed_hash(&seed).await?;
        let code: String = seed.as_str().chars().take(16).collect();
        let code = Token::parse(&code).map_err(|_| Fault::Damaged("code"))?;
        let hash = self.outside.keyed_hash(code.as_str()).await?;
        Ok((code, hash.as_str().to_owned()))
    }

    async fn give(
        &self,
        ctx: &mut Context,
        done: &Completed,
        offers: &[(String, String)],
        profile: &Profile,
    ) -> Result<Given, Fault> {
        let mut codes = Vec::new();
        let mut hashes = Vec::new();
        for (offer, _) in offers.iter().filter(|(_, kind)| kind == "single") {
            let (code, hash) = self
                .single_code("market.movementCompleted", offer, done.movement)
                .await?;
            codes.push((offer.clone(), code));
            hashes.push(hash);
        }
        let new_ids: Vec<String> = offers
            .iter()
            .map(|_| MovementId::new(&*self.clock, &*self.random).to_string())
            .collect();
        self.boundaries.step_boundary(Boundary::new(
            "market.movementCompleted",
            "grant",
            Moment::BeforeChange,
        ));
        let (refused, issued) = ctx
            .transaction_boxed(Cause::event("market.movementCompleted"), |tx| {
                let (new_ids, codes, hashes) = (&new_ids, &codes, &hashes);
                Box::pin(async move {
                    let refused = grant(tx, done, offers, new_ids, profile).await?;
                    let issued = issue(tx, done, codes, hashes, profile).await?;
                    Ok::<_, Fault>((refused, issued))
                })
            })
            .await?;
        codes.retain(|(offer, _)| issued.contains(offer));
        Ok(Given { refused, codes })
    }

    /// Cancels or reduces what a source earned in proportion to what was given back, and frees
    /// its budget; points already booked are taken back (`MKT-074`, `MKT-084`).
    ///
    /// # Errors
    /// Those of the database.
    pub async fn movement_linked(&self, ctx: &mut Context, linked: &Linked) -> Result<(), Fault> {
        if linked.amount.minor_units() <= 0 {
            return Err(Fault::invalid("amount"));
        }
        let (source, link) = (linked.source.to_string(), linked.link.to_string());
        let take = MovementId::new(&*self.clock, &*self.random).to_string();
        let second = MovementId::new(&*self.clock, &*self.random).to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.movementLinked",
            "link",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.movementLinked"), |tx| {
            let (source, link, take, second) = (&source, &link, &take, &second);
            Box::pin(async move {
                let amount = linked.amount;
                let params = (
                    &**source,
                    &**link,
                    amount.minor_units(),
                    amount.currency().code(),
                    &**take,
                );
                tx.optional::<LinkSource>(params).await?;
                let params = (
                    &**source,
                    &**link,
                    amount.minor_units(),
                    amount.currency().code(),
                    &**second,
                );
                tx.optional::<LinkMirror>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Asks `movement` for the benefits whose hold has ended, for the bookings of points
    /// taken back and for redemptions; what has no answer is asked again with the same
    /// movement, the longest untried first.
    ///
    /// # Errors
    /// Those of the database, and when the engine does not answer.
    pub async fn pay_benefits(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.payBenefits",
            "start",
            Moment::BeforeChange,
        ));
        let rows = ctx
            .transaction_boxed(Cause::job("market.payBenefits"), |tx| {
                Box::pin(async move {
                    let rows = tx.all::<StartRewards>((BATCH,)).await?;
                    Ok::<_, Fault>(rows)
                })
            })
            .await?;
        let count = rows.len();
        // One that gets no answer does not keep the others waiting.
        let mut silent = false;
        for row in rows {
            silent |= !self.send_benefit(ctx, row).await?;
        }
        let (takes, quiet) = self.send_takes(ctx).await?;
        let (redemptions, mute) = self.send_redemptions(ctx).await?;
        silent |= quiet || mute;
        if silent {
            return Err(Fault::unavailable());
        }
        Ok(count.saturating_add(takes).saturating_add(redemptions))
    }

    /// Asks for one benefit; `false` when no answer came.
    async fn send_benefit(&self, ctx: &mut Context, row: Due) -> Result<bool, Fault> {
        let (movement, benefit, party, shop, currency, amount) = row;
        // All of the points paid a debt: nothing is left to book.
        if amount == 0 {
            self.reward_finished(ctx, &movement, true).await?;
            return Ok(true);
        }
        let value = Money::new(currency_of(&currency)?, amount);
        let points = benefit == "points";
        let shop = shop.map(|s| ShopId::parse(&s).map_err(|_| Fault::Damaged("shop")));
        let ask = RewardAsk {
            movement: movement_of(&movement)?,
            kind: if points {
                RewardKind::PointsEarn
            } else {
                RewardKind::PromotionCredit
            },
            party: party_of(&party)?,
            shop: shop.transpose()?,
            money: (!points).then_some(value),
            points: points.then_some(value),
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.payBenefits",
            "send",
            Moment::BeforeSending,
        ));
        match self.outside.reward(&ask).await {
            Ok(Sent::Accepted) => {}
            Ok(Sent::Refused(_)) => {
                self.reward_finished(ctx, &movement, false).await?;
                self.alert_refused(ctx, "benefit_refused", &movement)
                    .await?;
            }
            Err(_) => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) async fn alert_refused(
        &self,
        ctx: &mut Context,
        reason: &'static str,
        movement: &str,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.payBenefits",
            "alert",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.payBenefits"), |tx| {
            Box::pin(async move {
                let alert = Alert {
                    reason,
                    subject: movement.to_owned(),
                };
                self.company.alert(tx, alert).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn reward_finished(
        &self,
        ctx: &mut Context,
        movement: &str,
        done: bool,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.payBenefits",
            "finish",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.payBenefits"), |tx| {
            Box::pin(async move { self.finish_reward(tx, movement, done).await })
        })
        .await
    }

    /// The known end of the movement of a benefit: only here is the budget used or freed.
    pub(crate) async fn finish_reward(
        &self,
        tx: &mut Tx<'_>,
        movement: &str,
        done: bool,
    ) -> Result<(), Fault> {
        let take = MovementId::new(&*self.clock, &*self.random).to_string();
        let lifetime = i64::from(self.settings.points_lifetime_days);
        let params = (movement, done, lifetime, &*take);
        let Some(row) = tx.optional::<FinishReward>(params).await? else {
            return Ok(());
        };
        let (party, offer, benefit, currency, value, points, to_shop, owed) = row;
        if owed > 0 {
            let alert = Alert {
                reason: "benefit_to_take_back",
                subject: movement.to_owned(),
            };
            self.company.alert(tx, alert).await?;
        }
        if !done || to_shop {
            return Ok(());
        }
        let party_id = party_of(&party)?;
        let offer_id = OfferId::parse(&offer).map_err(|_| Fault::Damaged("offer"))?;
        let value = Money::new(currency_of(&currency)?, value);
        let granted = MarketEvent::BenefitGranted(MarketBenefitGranted {
            party_id,
            offer_id,
            value,
        });
        kit_events::write(tx, &party, &granted).await?;
        if benefit == "points" && points > 0 {
            let earned = MarketEvent::PointsEarned(MarketPointsEarned { party_id, points });
            kit_events::write(tx, &party, &earned).await?;
        }
        Ok(())
    }
}

/// The offers that can apply to this movement, chosen before the bound.
async fn matching(
    ctx: &mut Context,
    done: &Completed,
    profile: &Profile,
) -> Result<Vec<(String, String)>, Fault> {
    let segments: Vec<&str> = profile.segments.iter().map(String::as_str).collect();
    let tags: Vec<&str> = profile.tags.iter().map(String::as_str).collect();
    let (at, source) = (done.at.to_string(), done.movement.to_string());
    let rows = ctx
        .read_boxed(|rx| {
            let (at, source, segments, tags) = (&at, &source, &segments, &tags);
            Box::pin(async move {
                let params = (
                    done.kind.as_str(),
                    &**at,
                    done.amount.currency().code(),
                    done.amount.minor_units(),
                    &**source,
                    profile.level.as_deref(),
                    &**segments,
                    &**tags,
                );
                rx.all::<MatchingOffers>(params).await
            })
        })
        .await?;
    Ok(rows)
}

async fn grant(
    tx: &mut Tx<'_>,
    done: &Completed,
    offers: &[(String, String)],
    new_ids: &[String],
    profile: &Profile,
) -> Result<Vec<String>, Fault> {
    let ids: Vec<&str> = offers.iter().map(|(id, _)| id.as_str()).collect();
    let new_ids: Vec<&str> = new_ids.iter().map(String::as_str).collect();
    let segments: Vec<&str> = profile.segments.iter().map(String::as_str).collect();
    let tags: Vec<&str> = profile.tags.iter().map(String::as_str).collect();
    let (party, source) = (done.payer.to_string(), done.movement.to_string());
    let at = done.at.to_string();
    let params = (
        &*ids,
        &*new_ids,
        &*party,
        done.kind.as_str(),
        &*source,
        done.amount.minor_units(),
        done.amount.currency().code(),
        done.fee.minor_units(),
        &*at,
        profile.level.as_deref(),
        &*segments,
        &*tags,
    );
    let rows = tx.all::<GrantBenefits>(params).await?;
    let refused = rows.into_iter().filter(|(_, said)| said == "NOT_AVAILABLE");
    Ok(refused.map(|(offer, _)| offer).collect())
}

async fn issue(
    tx: &mut Tx<'_>,
    done: &Completed,
    codes: &[(String, Token)],
    hashes: &[String],
    profile: &Profile,
) -> Result<Vec<String>, Fault> {
    if codes.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&str> = codes.iter().map(|(id, _)| id.as_str()).collect();
    let hashes: Vec<&str> = hashes.iter().map(String::as_str).collect();
    let segments: Vec<&str> = profile.segments.iter().map(String::as_str).collect();
    let tags: Vec<&str> = profile.tags.iter().map(String::as_str).collect();
    let (party, source) = (done.payer.to_string(), done.movement.to_string());
    let at = done.at.to_string();
    let params = (
        &*ids,
        &*hashes,
        &*party,
        done.kind.as_str(),
        &*source,
        done.amount.minor_units(),
        done.amount.currency().code(),
        &*at,
        profile.level.as_deref(),
        &*segments,
        &*tags,
    );
    let rows = tx.all::<IssueCoupons>(params).await?;
    Ok(rows.into_iter().map(|row| row.0).collect())
}

pub(crate) fn movement_of(text: &str) -> Result<MovementId, Fault> {
    MovementId::parse(text).map_err(|_| Fault::Damaged("movement"))
}

pub(crate) fn party_of(text: &str) -> Result<PartyId, Fault> {
    PartyId::parse(text).map_err(|_| Fault::Damaged("party"))
}

/// A currency of money or of points.
pub(crate) fn currency_of(code: &str) -> Result<Currency, Fault> {
    Currency::parse(code)
        .or_else(|_| Currency::parse_points(code))
        .map_err(|_| Fault::Damaged("currency"))
}
