// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! From the checks to the completed application. Each step asks the others outside any
//! transaction and records under a lock, so a stopped program goes on where it was.

use kit_db::{Cause, Context, Tx};
use kit_ids::{ApplicationId, PartyId};

use crate::app::{App, Step, is_done, lock_app, row};
use crate::checks::identity_of;
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::{Notice, Pack, Ports, ScreenResult};
use crate::queries::{
    ClaimIdentity, DropParts, KeepLevelBefore, LatestVerifications, PutStep, SetReviewDue,
};
use crate::{OnboardingJourneyStep, OnboardingKind, OnboardingState, tell};

/// What the checks of an application came to.
enum Outcome {
    /// Something has not answered yet.
    Wait,
    Repeat,
    Duplicate,
    Review {
        reason: &'static str,
        two: bool,
    },
    Approve,
}

impl<P: Ports> OnboardingModule<P> {
    /// Carries an application as far as the answers that are there allow.
    pub(crate) async fn advance(&self, ctx: &mut Context, id: ApplicationId) -> Result<(), Fault> {
        let pack = self.pack().await?;
        let Some((app, journey, steps)) = self.whole(ctx, id).await? else {
            return Ok(());
        };
        if app.state == OnboardingState::Checking {
            self.judge(ctx, &pack, &app, &journey, &steps).await?;
        }
        self.activate(ctx, &pack, id).await
    }

    async fn judge(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        app: &App,
        journey: &[OnboardingJourneyStep],
        steps: &[Step],
    ) -> Result<(), Fault> {
        // What was judged must still be there when the judgement is stored.
        let seen = Seen(app.id, app.version);
        let (outcome, screening) = self.outcome(ctx, app, journey, steps).await?;
        match outcome {
            Outcome::Wait => Ok(()),
            Outcome::Repeat => self.back_to_applicant(ctx, pack, seen).await,
            Outcome::Duplicate => self.close(ctx, seen, "duplicate").await,
            Outcome::Review { reason, two } => {
                self.to_review(ctx, pack, seen, screening, reason, two)
                    .await
            }
            Outcome::Approve => self.approve(ctx, seen).await,
        }
    }

    /// The order matters: the identity proof, then duplicates (`ONB-032`), then screening.
    async fn outcome(
        &self,
        ctx: &mut Context,
        app: &App,
        journey: &[OnboardingJourneyStep],
        steps: &[Step],
    ) -> Result<(Outcome, Option<&'static str>), Fault> {
        let id = app.id;
        let latest = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.all::<LatestVerifications>((row(id),)).await?) },
                )
            })
            .await?;
        if latest.iter().any(|v| v.3 == "requested") {
            return Ok((Outcome::Wait, None));
        }
        let asked = |step: &str| {
            journey
                .iter()
                .any(|s| s.code.as_str() == step && !s.optional)
        };
        let lost = |v: &&(kit_db::RowId, String, String, String)| {
            asked(&v.1) && matches!(v.3.as_str(), "failed" | "not_available")
        };
        if latest.iter().any(|v| lost(&v)) {
            return Ok((Outcome::Repeat, None));
        }
        let Some(party) = app.party else {
            return Ok((Outcome::Wait, None));
        };
        let identity = self.proven(app, steps)?;
        let proof = is_done(steps, "register") || is_done(steps, "document");
        let mut unclear = !proof || latest.iter().any(|v| v.3 == "unclear");
        // Before the proof has passed, nothing tells whether a number is a customer's.
        if !unclear && let Some(identity) = &identity {
            match self.ports.holder_of(&identity.number, party).await {
                None => return Ok((Outcome::Wait, None)),
                Some(Some(_))
                    if app.kind == OnboardingKind::NewCustomer && of_the_person(steps) =>
                {
                    return Ok((Outcome::Duplicate, None));
                }
                // A number alone proves nobody: staff look, the applicant learns nothing.
                Some(Some(_)) => unclear = true,
                Some(None) => {}
            }
        }
        // Only a register gives a name; a number that was merely typed is not recorded. A
        // customer's own record is not touched while there is doubt.
        let doubtless = app.kind == OnboardingKind::NewCustomer || !unclear;
        if let Some(identity) = identity
            .as_ref()
            .filter(|i| doubtless && !i.name.is_empty())
            && self.ports.record_register(party, identity).await.is_none()
        {
            return Ok((Outcome::Wait, None));
        }
        self.screened(party, unclear).await
    }

    async fn screened(
        &self,
        party: PartyId,
        unclear: bool,
    ) -> Result<(Outcome, Option<&'static str>), Fault> {
        // No answer is never an approval (`ONB-033`).
        let (screening, list) = match self.ports.screen(party).await {
            ScreenResult::Clear => ("clear", false),
            ScreenResult::Unclear { list } => ("unclear", list),
            ScreenResult::Unavailable => return Ok((Outcome::Wait, None)),
        };
        if screening == "clear" && !unclear {
            return Ok((Outcome::Approve, Some(screening)));
        }
        // A rating that is not known is treated as high (`ONB-035`).
        let two = list || self.ports.high_rating(party).await != Some(false);
        let reason = if screening == "clear" {
            "identity"
        } else {
            "screening"
        };
        Ok((Outcome::Review { reason, two }, Some(screening)))
    }

    /// The identity that register or document gave.
    pub(crate) fn proven(
        &self,
        app: &App,
        steps: &[Step],
    ) -> Result<Option<crate::ports::Identity>, Fault> {
        for code in ["register", "document"] {
            let data = steps
                .iter()
                .find(|s| s.code == code && s.status == "done")
                .and_then(|s| s.data.as_deref());
            let Some(data) = data else { continue };
            let bound = format!("step:{}:{code}", app.id);
            let found = identity_of(&self.secrets.open_text(&bound, data)?);
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    async fn back_to_applicant(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        seen: Seen,
    ) -> Result<(), Fault> {
        let id = seen.0;
        let lifetime = pack.settings.application_lifetime;
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            Box::pin(async move {
                let Some(mut app) = checking(tx, seen).await? else {
                    return Ok::<_, Fault>(());
                };
                let latest = tx.all::<LatestVerifications>((row(id),)).await?;
                let none: Option<&[u8]> = None;
                for (_, step, _, result) in &latest {
                    if matches!(result.as_str(), "failed" | "not_available") {
                        tx.run::<PutStep>((row(id), step, "failed", none, lifetime))
                            .await?;
                    }
                }
                app.state = OnboardingState::Collecting;
                app.screening = None;
                app.save(tx).await
            })
        })
        .await
    }

    async fn close(
        &self,
        ctx: &mut Context,
        seen: Seen,
        reason: &'static str,
    ) -> Result<(), Fault> {
        let id = seen.0;
        let closed = ctx
            .transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
                Box::pin(async move {
                    let Some(app) = checking(tx, seen).await? else {
                        return Ok::<_, Fault>(false);
                    };
                    refuse(tx, app, reason).await?;
                    Ok(true)
                })
            })
            .await?;
        if closed {
            self.ports.notify(id, Notice::Refused).await;
        }
        Ok(())
    }

    async fn to_review(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        seen: Seen,
        screening: Option<&'static str>,
        reason: &'static str,
        two: bool,
    ) -> Result<(), Fault> {
        let id = seen.0;
        let deadline = pack.settings.review_deadline;
        let moved = ctx
            .transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
                Box::pin(async move {
                    let Some(mut app) = checking(tx, seen).await? else {
                        return Ok::<_, Fault>(false);
                    };
                    app.state = OnboardingState::Review;
                    app.screening = screening.map(str::to_owned);
                    app.two_person = two;
                    app.reason = Some(reason.to_owned());
                    app.queued = false;
                    app.save(tx).await?;
                    tx.run::<SetReviewDue>((row(id), deadline)).await?;
                    tell::review_needed(tx, &app).await?;
                    Ok(true)
                })
            })
            .await?;
        if moved {
            self.queue_review(ctx, id).await?;
        }
        Ok(())
    }

    /// Puts the case into the queue and tells the applicant until when (`ONB-034`).
    pub(crate) async fn queue_review(
        &self,
        ctx: &mut Context,
        id: ApplicationId,
    ) -> Result<(), Fault> {
        let Some((app, ..)) = self.whole(ctx, id).await? else {
            return Ok(());
        };
        let Some(due) = app.review_due else {
            return Ok(());
        };
        if self.ports.queue(id, app.party, due).await.is_none() {
            return Ok(());
        }
        ctx.transaction_boxed(Cause::job("onboarding.Sweep"), |tx| {
            Box::pin(async move {
                if let Some(mut app) = lock_app(tx, id).await? {
                    app.queued = true;
                    app.save(tx).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.ports.notify(id, Notice::InReview(due)).await;
        Ok(())
    }

    async fn approve(&self, ctx: &mut Context, seen: Seen) -> Result<(), Fault> {
        let id = seen.0;
        let taken = ctx
            .transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
                Box::pin(async move {
                    let Some(mut app) = checking(tx, seen).await? else {
                        return Ok::<_, Fault>(false);
                    };
                    app.screening = Some("clear".to_owned());
                    if identity_taken(tx, &app).await? {
                        let by_person = of_the_person(&crate::app::steps(tx, id).await?);
                        let reason = if by_person { "duplicate" } else { "review" };
                        refuse(tx, app, reason).await?;
                        return Ok(true);
                    }
                    app.state = OnboardingState::Approved;
                    app.save(tx).await?;
                    Ok(false)
                })
            })
            .await?;
        if taken {
            self.ports.notify(id, Notice::Refused).await;
        }
        Ok(())
    }

    /// Activation of an approved application (`ONB-040`, `ONB-041`). Every call to another
    /// module can be asked again; the state changes only after all of them have answered.
    pub(crate) async fn activate(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
    ) -> Result<(), Fault> {
        let Some((app, journey, steps)) = self.whole(ctx, id).await? else {
            return Ok(());
        };
        if app.state != OnboardingState::Approved || app.expired {
            return Ok(());
        }
        let new = app.kind == OnboardingKind::NewCustomer;
        let device = app.channel != "app" || app.registered;
        if new && !(app.pin && device && is_done(&steps, "terms")) {
            return Ok(());
        }
        let Some(party) = app.party else {
            return Ok(());
        };
        // A level taken for a missed review does not come back through an upgrade.
        if !new && self.review_missed(ctx, party).await? {
            return Ok(());
        }
        let Some(before) = self.ports.level_of(party).await else {
            return Ok(());
        };
        let Some(before) = level_before(ctx, id, before).await? else {
            return Ok(());
        };
        if self.ports.activate(party).await.is_none()
            || self.ports.set_level(party, &app.level).await.is_none()
        {
            return Ok(());
        }
        if new && self.record_consents(&app, party, &steps).await?.is_none() {
            return Ok(());
        }
        let wallet = if new {
            let Some(wallet) = self.ports.open_first(party, id).await else {
                return Ok(());
            };
            Some(wallet)
        } else {
            None
        };
        let done = self
            .complete(ctx, pack, id, &journey, wallet, &before)
            .await?;
        if done {
            self.ports.notify(id, Notice::Completed).await;
            if new {
                // The shortest interval stands until `risk` has answered.
                let _later = self.rate(ctx, pack, party).await;
            }
        }
        Ok(())
    }

    /// The terms in the version accepted, and each consent by itself (`ONB-042`).
    async fn record_consents(
        &self,
        app: &App,
        party: PartyId,
        steps: &[Step],
    ) -> Result<Option<()>, Fault> {
        for (code, field, terms) in [
            ("terms", "termsVersion", true),
            ("consents", "purposes", false),
        ] {
            let data = steps.iter().find(|s| s.code == code);
            let Some(data) = data.and_then(|s| s.data.as_deref()) else {
                continue;
            };
            let bound = format!("step:{}:{code}", app.id);
            let written = self.secrets.open_text(&bound, data)?;
            let value: kit_contract::Value =
                serde_json::from_str(&written).map_err(|_| Fault::Damaged("consent"))?;
            let given = match value.get(field) {
                Some(kit_contract::Value::Array(list)) => list.clone(),
                Some(one) => vec![one.clone()],
                None => Vec::new(),
            };
            for what in given.iter().filter_map(kit_contract::Value::as_str) {
                if self.ports.give(party, app.id, what, terms).await.is_none() {
                    return Ok(None);
                }
            }
        }
        Ok(Some(()))
    }

    async fn complete(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        journey: &[OnboardingJourneyStep],
        wallet: Option<String>,
        before: &str,
    ) -> Result<bool, Fault> {
        let lifetime = pack.settings.application_lifetime;
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            let wallet = wallet.clone();
            Box::pin(async move {
                let found = lock_app(tx, id).await?;
                let Some(mut app) = found.filter(|a| a.state == OnboardingState::Approved) else {
                    return Ok::<_, Fault>(false);
                };
                app.wallet = wallet;
                app.level_set = true;
                app.state = OnboardingState::Completed;
                app.save(tx).await?;
                tx.run::<DropParts>((row(id), None)).await?;
                let none: Option<&[u8]> = None;
                let system = ["pin", "biometrics", "first_wallet", "done", "screening"];
                for step in journey.iter().map(|s| s.code.as_str()) {
                    if system.contains(&step) {
                        tx.run::<PutStep>((row(id), step, "done", none, lifetime))
                            .await?;
                    }
                }
                if app.kind != OnboardingKind::Upgrade {
                    let party = app.party.ok_or(Fault::Damaged("party"))?;
                    self.schedule_review(tx, pack, id, party).await?;
                }
                tell::completed(tx, &app, before).await?;
                Ok(true)
            })
        })
        .await
    }
}

/// Keeps the level before it is changed: after a stop the changed level is not taken for it.
async fn level_before(
    ctx: &mut Context,
    id: ApplicationId,
    now: String,
) -> Result<Option<String>, Fault> {
    ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
        let now = now.clone();
        Box::pin(async move {
            let kept = tx
                .optional::<KeepLevelBefore>((row(id), now.as_str()))
                .await?;
            Ok::<_, Fault>(kept.map(|(level,)| level))
        })
    })
    .await
}

/// Whether a picture of the person or of the document has passed, not only a number.
fn of_the_person(steps: &[Step]) -> bool {
    is_done(steps, "face") || is_done(steps, "document")
}

/// An application and the version of it that was judged.
#[derive(Clone, Copy)]
struct Seen(ApplicationId, i64);

async fn checking(tx: &mut Tx<'_>, seen: Seen) -> Result<Option<App>, Fault> {
    let app = lock_app(tx, seen.0).await?;
    Ok(app.filter(|a| a.state == OnboardingState::Checking && a.version == seen.1))
}

/// Whether another application holds the identity; the second to ask waits for the first.
pub(crate) async fn identity_taken(tx: &mut Tx<'_>, app: &App) -> Result<bool, Fault> {
    let Some(identity) = &app.identity else {
        return Ok(false);
    };
    if app.kind != OnboardingKind::NewCustomer {
        return Ok(false);
    }
    let found = tx
        .optional::<ClaimIdentity>((identity, row(app.id)))
        .await?;
    Ok(found.ok_or(Fault::Damaged("claim"))?.0)
}

pub(crate) async fn refuse(tx: &mut Tx<'_>, mut app: App, reason: &str) -> Result<(), Fault> {
    app.state = OnboardingState::Refused;
    app.reason = Some(reason.to_owned());
    app.save(tx).await?;
    tell::refused(tx, &app).await
}
