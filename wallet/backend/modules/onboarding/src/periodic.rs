// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The periodic review of the data of a customer (`ONB-077` to `ONB-079`). A missed review
//! lowers the level once and never blocks the money; approval gives back what was taken.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, PartyId};

use crate::app::code;
use crate::fault::{Fault, refusal};
use crate::module::OnboardingModule;
use crate::ports::{Notice, Pack, Ports, ReviewRating};
use crate::queries::{
    AddReview, AddReviewApproval, ClaimLowering, DueReviews, FinishReview, LoweringDone,
    OpenReview, OverdueReview, RateReview, RemindReview, ReviewParty,
};
use crate::review_approval::Approving;
use crate::rules::higher;
use crate::{ApproveDataReviewResponse, OnboardingError, OnboardingEvent, OnboardingLevelReached};

/// Reviews taken in one round.
const PAGE: i64 = 100;

const CAUSE: &str = "onboarding.DataReview";

fn days(pack: &Pack, rating: ReviewRating) -> i32 {
    match rating {
        ReviewRating::Low => pack.settings.review_days_low,
        ReviewRating::Medium => pack.settings.review_days_medium,
        ReviewRating::High => pack.settings.review_days_high,
    }
}

/// The shortest of the three intervals, for a rating that is not known.
fn shortest(pack: &Pack) -> i32 {
    let settings = &pack.settings;
    settings
        .review_days_high
        .min(settings.review_days_medium)
        .min(settings.review_days_low)
}

async fn level_changed(tx: &mut Tx<'_>, party: PartyId, old: &str, new: &str) -> Result<(), Fault> {
    let event = OnboardingLevelReached {
        party_id: party,
        old_level: code(old)?,
        new_level: code(new)?,
    };
    kit_events::write(tx, party, &OnboardingEvent::LevelReached(event)).await?;
    Ok(())
}

/// The open review of a customer.
struct Open {
    id: RowId,
    state: String,
    before: Option<String>,
    to: Option<String>,
    lowered: bool,
}

impl<P: Ports> OnboardingModule<P> {
    /// The first review of a new customer, in the transaction that completes the registration.
    /// The rating is not known there, so it is due after the shortest interval.
    pub(crate) async fn schedule_review(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        application: ApplicationId,
        party: PartyId,
    ) -> Result<(), Fault> {
        let today = pack.today.to_string();
        let party = party.to_string();
        let id = RowId::new(application.to_bytes());
        tx.run::<AddReview>((id, &party, &today, shortest(pack)))
            .await?;
        Ok(())
    }

    /// `risk.partyRatingChanged`: the due date follows the rating that `risk` states now, so
    /// that a late event changes nothing. An overdue review stays overdue.
    ///
    /// # Errors
    /// A failure of the database; the event is delivered again.
    pub async fn rating_changed(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), Refusal<OnboardingError>> {
        let done = async {
            let pack = self.pack().await?;
            self.rate(ctx, &pack, party).await
        };
        done.await.map_err(refusal)
    }

    pub(crate) async fn rate(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        party: PartyId,
    ) -> Result<(), Fault> {
        let rating = self.ports.rating(party).await;
        let interval = rating.map_or_else(|| shortest(pack), |r| days(pack, r));
        let word = rating.map(ReviewRating::word);
        let holder = party.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.periodic",
            "rate 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event(CAUSE), |tx| {
            let holder = holder.as_str();
            Box::pin(async move {
                tx.run::<RateReview>((holder, word, interval)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// One round: reminders, and the lowering of the level after the grace.
    pub(crate) async fn reviews_due(&self, ctx: &mut Context, pack: &Pack) -> Result<(), Fault> {
        let today = pack.today.to_string();
        let settings = &pack.settings;
        let params = (
            settings.review_reminder_days,
            settings.review_grace_days,
            settings.enquiry_interval,
        );
        let due = ctx
            .read_boxed(|rx| {
                let today = today.as_str();
                Box::pin(async move {
                    let params = (today, params.0, params.1, params.2, PAGE);
                    Ok::<_, Fault>(rx.all::<DueReviews>(params).await?)
                })
            })
            .await?;
        let mut first = Ok(());
        for (id, overdue, late) in due {
            let done = if overdue {
                self.lower(ctx, pack, id).await
            } else if late {
                self.overdue_one(ctx, pack, id).await
            } else {
                self.remind(ctx, pack, id).await
            };
            first = first.and(done);
        }
        first
    }

    /// Whether the open review of this customer is overdue.
    pub(crate) async fn review_missed(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<bool, Fault> {
        match self.open_review_of(ctx, &party.to_string()).await {
            Ok(open) => Ok(open.state == "overdue"),
            Err(Fault::General(GeneralError::NotFound)) => Ok(false),
            Err(fault) => Err(fault),
        }
    }

    /// Marked before it is sent: a reminder is not repeated (`ONB-078`).
    async fn remind(&self, ctx: &mut Context, pack: &Pack, id: RowId) -> Result<(), Fault> {
        let today = pack.today.to_string();
        let before = pack.settings.review_reminder_days;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.periodic",
            "remind 1",
            Moment::BeforeChange,
        ));
        let party = ctx
            .transaction_boxed(Cause::job(CAUSE), |tx| {
                let today = today.as_str();
                Box::pin(async move {
                    let params = (id, today, before);
                    Ok::<_, Fault>(tx.optional::<RemindReview>(params).await?)
                })
            })
            .await?;
        if let Some((party,)) = party {
            let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            self.ports.notify_party(party, Notice::ReviewDue).await;
        }
        Ok(())
    }

    /// Fixes what the level was and what it becomes, then lowers it. A level that is not
    /// above the fallback is left as it is: a missed review never raises.
    async fn overdue_one(&self, ctx: &mut Context, pack: &Pack, id: RowId) -> Result<(), Fault> {
        let party = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReviewParty>((id,)).await?) })
            })
            .await?;
        let Some((party,)) = party else {
            return Ok(());
        };
        let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
        let have = self.ports.level_of(party).await;
        let have = have.ok_or(Fault::unanswered())?;
        let fallback = pack.review_fallback_level.as_str();
        let lower = higher(&pack.levels, fallback, &have).then_some((have.as_str(), fallback));
        let today = pack.today.to_string();
        let grace = pack.settings.review_grace_days;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.periodic",
            "overdue_one 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            let today = today.as_str();
            Box::pin(async move {
                let params = (id, lower.map(|l| l.0), lower.map(|l| l.1), today, grace);
                tx.run::<OverdueReview>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.lower(ctx, pack, id).await
    }

    /// Only one caller at a time asks `parties`, so no late call lowers again after approval.
    async fn lower(&self, ctx: &mut Context, pack: &Pack, id: RowId) -> Result<(), Fault> {
        let interval = pack.settings.enquiry_interval;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.periodic",
            "lower 1",
            Moment::BeforeChange,
        ));
        let claimed = ctx
            .transaction_boxed(Cause::job(CAUSE), |tx| {
                Box::pin(async move {
                    let params = (id, interval);
                    Ok::<_, Fault>(tx.optional::<ClaimLowering>(params).await?)
                })
            })
            .await?;
        let Some((party, Some(before), Some(to))) = claimed else {
            return Ok(());
        };
        let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
        if self.ports.set_level(party, &to).await.is_none() {
            return Err(Fault::unanswered());
        }
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.periodic",
            "lower 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(CAUSE), |tx| {
            let (before, to) = (before.as_str(), to.as_str());
            Box::pin(async move {
                if tx.run::<LoweringDone>((id,)).await? == 1 {
                    level_changed(tx, party, before, to).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn open_review_of(&self, ctx: &mut Context, holder: &str) -> Result<Open, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<OpenReview>((holder,)).await?) })
            })
            .await?;
        let (id, state, before, to, lowered) = found.ok_or(GeneralError::NotFound)?;
        Ok(Open {
            id,
            state,
            before,
            to,
            lowered,
        })
    }

    /// The review of this customer is approved: the level comes back to what it was, never
    /// above, and only if nothing else has changed it since.
    pub(crate) async fn approve_review(
        &self,
        ctx: &mut Context,
        party: PartyId,
        approving: Approving,
    ) -> Result<ApproveDataReviewResponse, Fault> {
        let pack = self.pack().await?;
        let holder = party.to_string();
        let open = self.open_review_of(ctx, &holder).await?;
        let mut restored = None;
        if let (Some(before), Some(to)) = (&open.before, &open.to) {
            if !open.lowered {
                return Err(GeneralError::ChangedMeanwhile.into());
            }
            let have = self.ports.level_of(party).await;
            let have = have.ok_or(Fault::unanswered())?;
            if have == *to && higher(&pack.levels, &have, before) {
                self.boundaries.step_boundary(Boundary::new(
                    "onboarding.ApproveDataReview",
                    "restore_level",
                    Moment::BeforeSending,
                ));
                if self.ports.set_level(party, before).await.is_none() {
                    return Err(Fault::unanswered());
                }
                restored = Some((to.as_str(), before.as_str()));
            } else if have == *before && to != before {
                // A run that stopped after the level was given back has not told it.
                restored = Some((to.as_str(), before.as_str()));
            }
        }
        let next = RowId::new(ApplicationId::new(&*self.clock, &*self.random).to_bytes());
        let today = pack.today.to_string();
        let interval = shortest(&pack);
        let (id, state) = (open.id, open.state.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.ApproveDataReview",
            "approve_review",
            Moment::BeforeChange,
        ));
        let approving = &approving;
        let answer = ctx
            .transaction_boxed(Cause::operation("onboarding.ApproveDataReview"), |tx| {
                let (holder, today) = (holder.as_str(), today.as_str());
                Box::pin(async move {
                    if let Some(first) = self.first_answer(tx, &approving.once).await? {
                        return Ok::<_, Fault>(first);
                    }
                    if tx.run::<FinishReview>((id, state)).await? != 1 {
                        return Err(GeneralError::ChangedMeanwhile.into());
                    }
                    let (first, second) = (&*approving.first, &*approving.second);
                    let params = (id, holder, first, second, &*approving.reason);
                    tx.run::<AddReviewApproval>(params).await?;
                    tx.run::<AddReview>((next, holder, today, interval)).await?;
                    if let Some((from, to)) = restored {
                        level_changed(tx, party, from, to).await?;
                    }
                    let answer = ApproveDataReviewResponse { party_id: party };
                    self.keep_answer(tx, &approving.once, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        // The date follows the rating; where that fails, the event of `risk` brings it.
        if let Err(fault) = self.rate(ctx, &pack, party).await {
            drop(fault);
            eprintln!("the next review is due after the shortest interval");
        }
        Ok(answer)
    }
}
