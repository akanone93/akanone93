// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One step of an application: who may give it, in which order, and its storing.

use kit_contract::{Admitted, Assurance, Caller, Channel, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::ApplicationId;

use crate::app::{
    App, Step, all_given, in_order, is_done, lock_app, next_step, row, steps, stored_journey,
    with_added,
};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::once::Once;
use crate::ports::{Pack, Ports};
use crate::queries::{PutStep, TouchApplication};
use crate::rules::{SYSTEM_STEPS, of_age};
use crate::step_data::written;
use crate::views::{etag, owns};
use crate::{
    OnboardingError, OnboardingJourneyStep, OnboardingKind, OnboardingPerson, OnboardingState,
    OnboardingStepData, OnboardingStepStatus, SubmitStepRequest, SubmitStepResponse, Within, op,
    tell,
};

/// A locked application with its journey and steps.
pub(crate) struct Open {
    pub(crate) app: App,
    pub(crate) journey: Vec<OnboardingJourneyStep>,
    pub(crate) steps: Vec<Step>,
}

pub(crate) async fn open(tx: &mut Tx<'_>, pack: &Pack, app: App) -> Result<Open, Fault> {
    let journey = with_added(stored_journey(tx, &app).await?, &pack.added(&app))?;
    let steps = steps(tx, app.id).await?;
    Ok(Open {
        app,
        journey,
        steps,
    })
}

/// The refusal of a step for an application that is over (`ONB-007`, `ONB-037`).
pub(crate) fn ended(app: &App) -> Result<(), Fault> {
    match app.state {
        OnboardingState::Refused if app.reason.as_deref() == Some("duplicate") => {
            Err(OnboardingError::SignInInstead.into())
        }
        OnboardingState::Refused => Err(OnboardingError::ApplicationRefused.into()),
        _ if app.is_final() || app.has_run_out() => Err(OnboardingError::ApplicationEnded.into()),
        _ => Ok(()),
    }
}

/// Whether the step still has to be taken; refuses one that cannot be taken now.
pub(crate) fn to_take(open: &Open, step: &str) -> Result<bool, Fault> {
    if open.journey.iter().all(|s| s.code.as_str() != step) {
        return Err(Fault::invalid("step_code"));
    }
    if is_done(&open.steps, step) {
        return Ok(false);
    }
    if open.app.state != OnboardingState::Collecting || !in_order(&open.journey, &open.steps, step)
    {
        return Err(OnboardingError::StepOrder.into());
    }
    Ok(true)
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn submit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitStep>,
        request: SubmitStepRequest,
    ) -> Result<SubmitStepResponse, Fault> {
        let captured = self
            .capturing(
                ctx,
                admitted,
                request.application_id,
                request.step_code.as_str(),
            )
            .await?;
        let done = self.submitted(ctx, admitted, request).await;
        // Who captured learns the state, never why it ended.
        match done {
            Err(Fault::Refused(
                OnboardingError::SignInInstead | OnboardingError::ApplicationRefused,
            )) if captured => Err(OnboardingError::ApplicationEnded.into()),
            done => done,
        }
    }

    async fn submitted(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitStep>,
        request: SubmitStepRequest,
    ) -> Result<SubmitStepResponse, Fault> {
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.kept(ctx, &once).await? {
            return Ok(first);
        }
        let pack = self.pack().await?;
        let id = request.application_id;
        let step = request.step_code.as_str();
        if step == "phone" {
            let answer = self
                .phone_step(ctx, admitted, &pack, &once, id, request.data.as_ref())
                .await?;
            self.advance(ctx, id).await?;
            return Ok(answer);
        }
        self.other_step(ctx, admitted, &pack, id, step, request.data.as_ref())
            .await?;
        self.advance(ctx, id).await?;
        self.answer(ctx, &once, &pack, id, step).await
    }

    async fn kept(
        &self,
        ctx: &mut Context,
        once: &Once,
    ) -> Result<Option<SubmitStepResponse>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.submit",
            "kept 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            Box::pin(async move { self.first_answer(tx, once).await })
        })
        .await
    }

    async fn other_step(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitStep>,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
        data: Option<&OnboardingStepData>,
    ) -> Result<(), Fault> {
        let take = self.may_take(ctx, admitted, pack, id, step).await??;
        if !take || SYSTEM_STEPS.contains(&step) {
            return Ok(());
        }
        match (step, data) {
            ("organisation_data", Some(OnboardingStepData::Organisation(data))) => {
                self.organisation_step(ctx, pack, id, data).await
            }
            ("owners" | "representatives", Some(OnboardingStepData::RelatedPersons(given))) => {
                self.persons_step(ctx, pack, id, step, given).await
            }
            ("organisation_documents", Some(OnboardingStepData::File(part))) => {
                self.paper_step(ctx, pack, id, part).await
            }
            ("organisation_data" | "organisation_documents" | "owners" | "representatives", _) => {
                Err(Fault::invalid("data"))
            }
            ("register" | "document" | "face", Some(data)) => {
                let by = match admitted.principal().caller() {
                    Caller::Agent => "agent",
                    Caller::Staff => "staff",
                    _ => "applicant",
                };
                self.identity_step(ctx, pack, id, step, data, by).await
            }
            ("personal_data", Some(OnboardingStepData::Person(person))) => {
                self.person_step(ctx, pack, id, person).await
            }
            (_, Some(data)) => {
                if let OnboardingStepData::Address(address) = data {
                    let region = address.region.as_ref();
                    let region = region.map(|region| region.reveal_for(&Within).clone());
                    let country = address.country.as_str();
                    self.served(country, region.as_deref()).await?;
                }
                let written = written(pack, step, data)?;
                self.store(ctx, pack, id, step, &written, None).await
            }
            (_, None) => Err(Fault::invalid("data")),
        }
    }

    /// Refuses a place that the institution does not serve (`CFG-064`). Unknown is a no.
    pub(crate) async fn served(&self, country: &str, region: Option<&str>) -> Result<(), Fault> {
        let said = self.ports.place(country, region).await;
        let said = said.ok_or(Fault::unanswered())?;
        said.map_err(|refused| Fault::Passed(Box::new(refused)))
    }

    /// Ownership, end, device and order, before anything is done for the step.
    async fn may_take(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitStep>,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
    ) -> Result<Result<bool, OnboardingError>, Fault> {
        let level = admitted
            .principal()
            .device()
            .map_or(Assurance::Al0, |d| d.assurance);
        let remote = admitted.principal().channel() == Channel::App;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.submit",
            "may_take 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            Box::pin(async move {
                let found = lock_app(tx, id).await?;
                let app = found
                    .filter(|app| owns(app, admitted))
                    .ok_or(GeneralError::NotFound)?;
                if app.has_run_out() {
                    self.expire(tx, app).await?;
                    return Ok::<_, Fault>(Err(OnboardingError::ApplicationEnded));
                }
                ended(&app)?;
                let checked = matches!(step, "register" | "document" | "face");
                if checked && remote && level < Assurance::Al2 {
                    return Err(OnboardingError::RemoteCheckNotPossible.into());
                }
                // The terms and consents of a minor are those of the guardian.
                let party = admitted.principal().party().map(|p| p.to_string());
                if app.kind == OnboardingKind::Minor
                    && matches!(step, "terms" | "consents")
                    && party != app.acting
                {
                    return Err(GeneralError::NotAllowed.into());
                }
                if let Some(device) = admitted.principal().device()
                    && admitted.principal().caller() == Caller::Customer
                {
                    let party = admitted.principal().party();
                    let device = device.id.to_string();
                    self.own_phone(tx, &app, &device, party).await?;
                }
                let open = open(tx, pack, app).await?;
                Ok(Ok(to_take(&open, step)?))
            })
        })
        .await
    }

    async fn person_step(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        person: &OnboardingPerson,
    ) -> Result<(), Fault> {
        let born = person.date_of_birth.reveal_for(&Within);
        let kind = self
            .whole(ctx, id)
            .await?
            .ok_or(GeneralError::NotFound)?
            .0
            .kind;
        let name = person.name.display_name.reveal_for(&Within);
        if !of_age(pack, kind, born) {
            return Err(OnboardingError::AgeNotAllowed.into());
        }
        let party = self.ports.prospect(id, name, born).await;
        let party = party.ok_or(Fault::unanswered())?;
        let written = person.write().to_string();
        self.store(ctx, pack, id, "personal_data", &written, Some(party))
            .await
    }

    pub(crate) async fn store(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
        written: &str,
        party: Option<kit_ids::PartyId>,
    ) -> Result<(), Fault> {
        let sealed = self
            .secrets
            .seal(&format!("step:{id}:{step}"), written.as_bytes())?;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.submit",
            "store 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            let sealed = &sealed;
            Box::pin(async move {
                let app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
                ended(&app)?;
                let mut open = open(tx, pack, app).await?;
                if !to_take(&open, step)? {
                    return Ok(());
                }
                if open.app.party.is_none() && party.is_some() {
                    open.app.party = party;
                    open.app.save(tx).await?;
                }
                self.finish_step(tx, pack, open, step, Some(sealed)).await
            })
        })
        .await
    }

    /// Stores a step as done, and goes to the checks once everything is there (`ONB-003`).
    pub(crate) async fn finish_step(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        open: Open,
        step: &str,
        data: Option<&[u8]>,
    ) -> Result<(), Fault> {
        let id = open.app.id;
        let lifetime = pack.settings.application_lifetime;
        let params = (row(id), step, "done", data, lifetime);
        tx.run::<PutStep>(params).await?;
        tx.run::<TouchApplication>((row(id), lifetime)).await?;
        let since = open.steps.iter().filter_map(|s| s.done_at).max();
        let since = since.unwrap_or(open.app.created);
        let now = tx.optional::<crate::queries::Moment>(()).await?;
        let now = now.ok_or(Fault::Damaged("moment"))?.0;
        tell::step_completed(tx, &open.app, step, now.saturating_sub(since)).await?;
        let done = steps(tx, id).await?;
        if open.app.state == OnboardingState::Collecting && all_given(&open.journey, &done) {
            let app = lock_app(tx, id).await?;
            let mut app = app.ok_or(Fault::Damaged("gone"))?;
            app.state = OnboardingState::Checking;
            app.save(tx).await?;
        }
        Ok(())
    }

    async fn answer(
        &self,
        ctx: &mut Context,
        once: &Once,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
    ) -> Result<SubmitStepResponse, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.submit",
            "answer 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            Box::pin(async move {
                // A second request at once gets what the first was answered.
                if let Some(first) = self.first_answer(tx, once).await? {
                    return Ok::<_, Fault>(first);
                }
                let answer = self.composed(tx, pack, id, step).await?;
                self.keep_answer(tx, once, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    pub(crate) async fn composed(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
    ) -> Result<SubmitStepResponse, Fault> {
        let app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
        if app.state == OnboardingState::Refused {
            ended(&app)?;
        }
        let open = open(tx, pack, app).await?;
        let stored = open.steps.iter().find(|s| s.code == step);
        let status = stored.map_or("open", |s| s.status.as_str());
        let next = next_step(&open.journey, &open.steps);
        Ok(SubmitStepResponse {
            state: open.app.state,
            step_status: OnboardingStepStatus::of(status).ok_or(Fault::Damaged("status"))?,
            next_step: next.map(crate::app::code).transpose()?,
            application_token: None,
            etag: etag(open.app.version)?,
        })
    }
}
