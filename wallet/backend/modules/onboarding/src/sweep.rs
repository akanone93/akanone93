// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes on without a request: answers that were missing, time limits, deletion, and what
//! other modules tell. Every piece can run again after a stop.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, DeviceId, PartyId, VerificationId};

use crate::app::{application_of, lock_app, row};
use crate::checks::Settled;
use crate::fault::{Fault, refusal};
use crate::module::OnboardingModule;
use crate::ports::{CheckAnswer, Notice, Pack, Ports};
use crate::queries::{
    DropDocument, DropParts, Due, DueDocuments, DueVerifications, FindPartySetup, FindToken,
    FindVerification, ListDocuments, PurgeApplication, PurgeSteps, PurgeVerifications,
    SetReviewDue,
};
use crate::{OnboardingError, OnboardingState, OnboardingState as S};

/// Rows taken in one round.
const PAGE: i64 = 100;

impl<P: Ports> OnboardingModule<P> {
    /// One round of the work that is due. A piece that fails does not hold up the others.
    ///
    /// # Errors
    /// The first failure of the round.
    pub async fn sweep(&self, ctx: &mut Context) -> Result<(), Refusal<OnboardingError>> {
        self.round(ctx).await.map_err(refusal)
    }

    async fn round(&self, ctx: &mut Context) -> Result<(), Fault> {
        let pack = self.pack().await?;
        let interval = pack.settings.enquiry_interval;
        let retention = pack.settings.unfinished_retention;
        let today = pack.today.to_string();
        let (checks, due, documents) = ctx
            .read_boxed(|rx| {
                let today = today.as_str();
                Box::pin(async move {
                    let checks = rx.all::<DueVerifications>((interval, PAGE)).await?;
                    let due = rx.all::<Due>((retention, PAGE)).await?;
                    let documents = rx.all::<DueDocuments>((today, PAGE)).await?;
                    Ok::<_, Fault>((checks, due, documents))
                })
            })
            .await?;
        let mut first = Ok(());
        for (verification,) in checks {
            first = first.and(self.ask_again(ctx, &pack, verification).await);
        }
        for (id,) in due {
            let done = match application_of(id) {
                Ok(id) => self.due_one(ctx, &pack, id).await,
                Err(fault) => Err(fault),
            };
            first = first.and(done);
        }
        for (document, reference) in documents {
            first = first.and(self.delete_image(ctx, document, &reference).await);
        }
        let closings = self.closures_due(ctx, &pack).await;
        let grown = self.grown_up(ctx, &pack).await;
        first
            .and(closings)
            .and(grown)
            .and(self.reviews_due(ctx, &pack).await)
    }

    /// Repeats a request that had no answer, and tells the applicant when it came
    /// (`ONB-028`).
    async fn ask_again(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        verification: RowId,
    ) -> Result<(), Fault> {
        let (app, step) = self.verification(ctx, pack, verification).await?;
        let settled = self.run_check(ctx, pack, app, verification, &step).await?;
        if settled != Settled::Waiting && settled != Settled::Ignored {
            self.ports.notify(app, Notice::Continue).await;
        }
        self.advance(ctx, app).await
    }

    async fn verification(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        verification: RowId,
    ) -> Result<(ApplicationId, String), Fault> {
        let wait = pack.settings.check_wait;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (verification, wait);
                    Ok::<_, Fault>(rx.optional::<FindVerification>(params).await?)
                })
            })
            .await?;
        let found = found.ok_or(kit_errors::GeneralError::NotFound)?;
        Ok((application_of(found.0)?, found.1))
    }

    /// The answer of a callback. A repeat, or one for a finished check, has no effect
    /// (`ONB-029`).
    ///
    /// # Errors
    /// `NotFound` for a verification that does not exist.
    pub async fn record_result(
        &self,
        ctx: &mut Context,
        verification: VerificationId,
        answer: CheckAnswer,
    ) -> Result<(), Refusal<OnboardingError>> {
        let verification = RowId::new(verification.to_bytes());
        let done = async {
            let pack = self.pack().await?;
            let (app, _) = self.verification(ctx, &pack, verification).await?;
            let settled = self.settle(ctx, &pack, app, verification, answer).await?;
            if settled != Settled::Ignored {
                self.advance(ctx, app).await?;
            }
            Ok::<_, Fault>(())
        };
        done.await.map_err(refusal)
    }

    async fn due_one(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
    ) -> Result<(), Fault> {
        let Some((app, ..)) = self.whole(ctx, id).await? else {
            return Ok(());
        };
        if app.has_run_out() {
            self.boundaries.step_boundary(Boundary::new(
                "onboarding.sweep",
                "due_one 1",
                Moment::BeforeChange,
            ));
            return ctx
                .transaction_boxed(Cause::job("onboarding.Sweep"), |tx| {
                    Box::pin(async move {
                        match lock_app(tx, id).await? {
                            Some(app) if app.has_run_out() => self.expire(tx, app).await,
                            _ => Ok::<_, Fault>(()),
                        }
                    })
                })
                .await;
        }
        match app.state {
            S::Review if !app.queued => self.queue_review(ctx, id).await,
            S::Review if app.late => self.overdue(ctx, pack, id).await,
            S::Expired | S::Abandoned if !app.purged => self.purge(ctx, id).await,
            _ => self.advance(ctx, id).await,
        }
    }

    /// Alerts staff and states a new time; it never approves (`ONB-034`).
    async fn overdue(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
    ) -> Result<(), Fault> {
        self.ports.overdue(id).await;
        let deadline = pack.settings.review_deadline;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.sweep",
            "overdue 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("onboarding.Sweep"), |tx| {
            Box::pin(async move {
                if let Some(mut app) = lock_app(tx, id).await?
                    && app.state == OnboardingState::Review
                {
                    app.queued = false;
                    app.save(tx).await?;
                    tx.run::<SetReviewDue>((row(id), deadline)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.queue_review(ctx, id).await
    }

    /// Deletes data and images of an unfinished application; the counters stay (`ONB-008`).
    async fn purge(&self, ctx: &mut Context, id: ApplicationId) -> Result<(), Fault> {
        let documents = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ListDocuments>((row(id),)).await?) })
            })
            .await?;
        for (document, _, _, _, reference) in documents {
            self.delete_image(ctx, document, &reference).await?;
        }
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.sweep",
            "purge 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("onboarding.Sweep"), |tx| {
            Box::pin(async move {
                let Some(mut app) = lock_app(tx, id).await? else {
                    return Ok::<_, Fault>(());
                };
                app.purged = true;
                tx.run::<PurgeSteps>((row(id),)).await?;
                tx.run::<PurgeVerifications>((row(id),)).await?;
                tx.run::<DropParts>((row(id), None)).await?;
                tx.run::<PurgeApplication>((row(id),)).await?;
                Ok(())
            })
        })
        .await
    }

    /// The object first, then its mark: a stop between them deletes again.
    async fn delete_image(
        &self,
        ctx: &mut Context,
        document: RowId,
        reference: &str,
    ) -> Result<(), Fault> {
        if self.ports.delete(reference).await.is_none() {
            return Err(Fault::unanswered());
        }
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.sweep",
            "delete_image 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("onboarding.Sweep"), |tx| {
            Box::pin(async move {
                tx.run::<DropDocument>((document,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// `identity.pinChanged` for a person.
    ///
    /// # Errors
    /// A failure of the database; the event is delivered again.
    pub async fn pin_changed(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), Refusal<OnboardingError>> {
        self.told(ctx, party, true).await.map_err(refusal)
    }

    /// `identity.deviceRegistered` for a person.
    ///
    /// # Errors
    /// A failure of the database; the event is delivered again.
    pub async fn device_registered(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), Refusal<OnboardingError>> {
        self.told(ctx, party, false).await.map_err(refusal)
    }

    async fn told(&self, ctx: &mut Context, party: PartyId, pin: bool) -> Result<(), Fault> {
        let holder = party.to_string();
        let event = if pin {
            "identity.pinChanged"
        } else {
            "identity.deviceRegistered"
        };
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.sweep",
            "told 1",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::event(event), |tx| {
                let holder = holder.as_str();
                Box::pin(async move {
                    let open = tx.optional::<FindPartySetup>((holder,)).await?;
                    let Some((id,)) = open else {
                        return Ok::<_, Fault>(None);
                    };
                    let id = application_of(id)?;
                    // A PIN after the handover time does not revive the application.
                    if let Some(mut app) = lock_app(tx, id).await?
                        && !app.has_run_out()
                    {
                        app.pin |= pin;
                        app.registered |= !pin;
                        app.save(tx).await?;
                    }
                    Ok(Some(id))
                })
            })
            .await?;
        match found {
            Some(id) => self.advance(ctx, id).await,
            None => Ok(()),
        }
    }

    /// The application that a token issued after the phone proof opens on this phone, for
    /// the request layer. A token of an earlier phone opens nothing (`ONB-005`).
    ///
    /// # Errors
    /// A failure of the database.
    pub async fn applicant_of(
        &self,
        ctx: &mut Context,
        token: &str,
        device: DeviceId,
    ) -> Result<Option<ApplicationId>, Refusal<OnboardingError>> {
        let done = async {
            let hash = self.secrets.hash("token", &[token.as_bytes()])?;
            let device = device.to_string();
            let found = ctx
                .read_boxed(|rx| {
                    let device = device.as_str();
                    Box::pin(async move {
                        let params = (&hash.as_bytes()[..], device);
                        Ok::<_, Fault>(rx.optional::<FindToken>(params).await?)
                    })
                })
                .await?;
            found.map(|(id,)| application_of(id)).transpose()
        };
        done.await.map_err(refusal)
    }
}
