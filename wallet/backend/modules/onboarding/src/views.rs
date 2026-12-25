// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module answers about applications and requirements.

use kit_class::Personal;
use kit_contract::{Admitted, Caller, Token};
use kit_db::{Context, RowId};
use kit_ids::ApplicationId;

use crate::app::{
    App, Step, code, instant, is_done, journey_of, next_step, read_app, read_steps, row, with_added,
};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::{Pack, Ports, kind_word};
use crate::queries::{
    AdultStepsDue, CurrentJourney, FindJourney, FindPartyOpen, HeldSteps, ListApplications,
    OpenReview,
};
use crate::{
    GetApplicationRequest, GetApplicationResponse, GetRequirementsRequest, GetRequirementsResponse,
    ListApplicationsRequest, ListApplicationsResponse, OnboardingApplication,
    OnboardingApplicationSummary, OnboardingChannel, OnboardingDocumentKind, OnboardingJourneyStep,
    OnboardingKind, OnboardingState, OnboardingStep, OnboardingStepStatus, op,
};

/// Whether the caller is the applicant: the signed-in party of the application, or the phone on
/// which the number was proven.
pub(crate) fn owns<O>(app: &App, admitted: &Admitted<O>) -> bool
where
    O: kit_contract::Declared,
{
    let principal = admitted.principal();
    // Who captured acts on what he captured, and on nothing else.
    if matches!(principal.caller(), Caller::Agent | Caller::Staff) {
        return app.assisted_by == Some(principal.name());
    }
    let device = principal.device().map(|d| d.id.to_string());
    let same_phone = app.device.is_some() && app.device == device;
    match principal.party() {
        Some(party) => {
            app.party == Some(party)
                || app.acting == Some(party.to_string())
                || (app.party.is_none() && same_phone)
        }
        // An upgrade belongs to a customer: without a sign-in the phone alone opens nothing.
        None => app.kind != crate::OnboardingKind::Upgrade && same_phone,
    }
}

/// The application as the interface shows it. A customer never sees why (`ONB-037`).
pub(crate) fn view(
    app: &App,
    journey: &[OnboardingJourneyStep],
    steps: &[Step],
    staff: bool,
) -> Result<OnboardingApplication, Fault> {
    let shown: Vec<OnboardingStep> = journey
        .iter()
        .map(|wanted| {
            let stored = steps.iter().find(|s| s.code == wanted.code.as_str());
            let status = stored.filter(|s| !s.stale).map_or("open", |s| &s.status);
            Ok(OnboardingStep {
                code: wanted.code.clone(),
                status: OnboardingStepStatus::of(status).ok_or(Fault::Damaged("status"))?,
                done_at: stored.and_then(|s| s.done_at).map(instant).transpose()?,
                valid_until: stored
                    .and_then(|s| s.valid_until)
                    .map(instant)
                    .transpose()?,
            })
        })
        .collect::<Result<_, Fault>>()?;
    let next = next_step(journey, steps).filter(|_| !app.is_final());
    let reason = app.reason.as_deref().filter(|_| staff);
    let running = matches!(
        app.state,
        OnboardingState::Started | OnboardingState::Collecting | OnboardingState::Approved
    );
    Ok(OnboardingApplication {
        id: app.id,
        kind: app.kind,
        party_id: app.party,
        masked_phone: app.masked.clone().map(Personal::new),
        target_level: code(&app.level)?,
        journey_code: code(&app.journey)?,
        journey_version: u32::try_from(app.journey_version).map_err(|_| Fault::Damaged("v"))?,
        state: app.state,
        reason_code: reason.map(code).transpose()?,
        channel: OnboardingChannel::of(&app.channel).ok_or(Fault::Damaged("channel"))?,
        steps: shown,
        next_step: next.map(code).transpose()?,
        created_at: instant(app.created)?,
        updated_at: instant(app.updated)?,
        expires_at: running.then(|| instant(app.expires)).transpose()?,
        etag: etag(app.version)?,
    })
}

pub(crate) fn etag(version: i64) -> Result<Token, Fault> {
    Token::parse(&version.to_string()).map_err(|_| Fault::Damaged("etag"))
}

impl<P: Ports> OnboardingModule<P> {
    /// An application with its journey and steps, read at one time.
    pub(crate) async fn whole(
        &self,
        ctx: &mut Context,
        id: ApplicationId,
    ) -> Result<Option<(App, Vec<OnboardingJourneyStep>, Vec<Step>)>, Fault> {
        let pack = self.pack().await?;
        ctx.read_boxed(|rx| {
            let pack = &pack;
            Box::pin(async move {
                let Some(app) = read_app(rx, id).await? else {
                    return Ok(None);
                };
                let params = (app.journey.as_str(), app.journey_version);
                let found = rx.optional::<FindJourney>(params).await?;
                let journey = journey_of(&found.ok_or(Fault::Damaged("journey"))?.0)?;
                let journey = with_added(journey, &pack.added(&app))?;
                let steps = read_steps(rx, id).await?;
                Ok::<_, Fault>(Some((app, journey, steps)))
            })
        })
        .await
    }

    pub(crate) async fn application(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetApplication>,
        request: GetApplicationRequest,
    ) -> Result<GetApplicationResponse, Fault> {
        let principal = admitted.principal();
        let staff = principal.caller() == Caller::Staff;
        let found = self.whole(ctx, request.application_id).await?;
        let (app, journey, steps) = found
            .filter(|(app, ..)| staff || owns(app, admitted))
            .ok_or(kit_errors::GeneralError::NotFound)?;
        let captured = app.assisted_by == Some(principal.name());
        let mut application = view(&app, &journey, &steps, staff && !captured)?;
        if captured || principal.caller() == Caller::Agent {
            application = state_only(application, &journey, &steps);
        }
        Ok(GetApplicationResponse { application })
    }

    pub(crate) async fn requirements(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRequirements>,
        request: GetRequirementsRequest,
    ) -> Result<GetRequirementsResponse, Fault> {
        let pack = self.pack().await?;
        let party = admitted.principal().party();
        let level = request.target_level.map(|l| l.as_str().to_owned());
        let level = level.unwrap_or_else(|| "level1".to_owned());
        if !pack.levels.contains(&level) {
            return Err(Fault::invalid("target_level"));
        }
        let kind = kind_word(request.kind);
        let today = pack.today.to_string();
        let have = match party {
            Some(party) => self.ports.level_of(party).await,
            None => None,
        };
        let higher = have.is_some_and(|have| crate::rules::higher(&pack.levels, &have, &level));
        let pack = &pack;
        let (journey, done, held, due) = ctx
            .read_boxed(|rx| {
                let (kind, level, today) = (kind.as_str(), level.as_str(), today.as_str());
                Box::pin(async move {
                    let params = (pack.country.as_str(), kind, level, today);
                    let found = rx.optional::<CurrentJourney>(params).await?;
                    let found = found.ok_or(kit_errors::GeneralError::NotFound)?;
                    let mut done = Vec::new();
                    let mut held = Vec::new();
                    // What the app has to show until it is done (`ONB-062`, `ONB-078`).
                    let mut due = None;
                    if let Some(party) = party {
                        let party = party.to_string();
                        let review = rx.optional::<OpenReview>((party.as_str(),)).await?;
                        if review.is_some_and(|r| r.1 == "reminded" || r.1 == "overdue") {
                            due = Some("data_review");
                        }
                        let adult = (party.as_str(), today);
                        if rx.optional::<AdultStepsDue>(adult).await?.is_some() {
                            due = Some("adult_steps");
                        }
                        held = rx.all::<HeldSteps>((party.as_str(),)).await?;
                        let open = rx.optional::<FindPartyOpen>((party.as_str(), kind)).await?;
                        if let Some((id,)) = open {
                            done = read_steps(rx, crate::app::application_of(id)?).await?;
                        }
                    }
                    Ok::<_, Fault>((journey_of(&found.2)?, done, held, due))
                })
            })
            .await?;
        let steps: Vec<_> = journey
            .into_iter()
            .filter(|s| !is_done(&done, s.code.as_str()))
            .filter(|s| held.iter().all(|(code,)| code != s.code.as_str()))
            .collect();
        let documents = steps
            .iter()
            .filter_map(|s| match s.code.as_str() {
                "document" => Some(OnboardingDocumentKind::IdentityFront),
                "face" => Some(OnboardingDocumentKind::Selfie),
                _ => None,
            })
            .collect();
        Ok(GetRequirementsResponse {
            target_level: code(&level)?,
            reason_code: due
                .or(higher.then_some("higher_level"))
                .map(code)
                .transpose()?,
            steps,
            documents,
        })
    }

    pub(crate) async fn applications(
        &self,
        ctx: &mut Context,
        request: ListApplicationsRequest,
        viewer: &str,
    ) -> Result<ListApplicationsResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(20).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => {
                crate::app::row_of(token.as_str()).ok_or(Fault::invalid("page_token"))?
            }
            None => RowId::new([0; 16]),
        };
        let state = request.state.map(OnboardingState::code);
        let kind = request.kind.map(OnboardingKind::code);
        let channel = request.channel.map(OnboardingChannel::code);
        let due = request.due_before.map(kit_ids::Instant::unix_millis);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (state, kind, channel, after, due, size, viewer);
                    Ok::<_, Fault>(rx.all::<ListApplications>(params).await?)
                })
            })
            .await?;
        let applications: Vec<_> = rows
            .iter()
            .map(|r| summary(&r.0))
            .collect::<Result<_, _>>()?;
        let full = i64::try_from(applications.len()).is_ok_and(|n| n == size);
        let next_page_token = applications
            .last()
            .filter(|_| full)
            .map(|a| {
                Token::parse(&crate::checks::hex(row(a.id))).map_err(|_| Fault::Damaged("token"))
            })
            .transpose()?;
        Ok(ListApplicationsResponse {
            applications,
            next_page_token,
            as_of: self.clock.now(),
        })
    }
}

fn summary(json: &str) -> Result<OnboardingApplicationSummary, Fault> {
    let damaged = || Fault::Damaged("summary");
    let v: kit_contract::Value = serde_json::from_str(json).map_err(|_| damaged())?;
    let text = |name: &str| v.get(name).and_then(kit_contract::Value::as_str);
    let millis = |name: &str| v.get(name).and_then(kit_contract::Value::as_i64);
    let id = text("id")
        .and_then(crate::app::row_of)
        .ok_or_else(damaged)?;
    Ok(OnboardingApplicationSummary {
        id: crate::app::application_of(id)?,
        kind: text("kind")
            .and_then(OnboardingKind::of)
            .ok_or_else(damaged)?,
        state: text("state")
            .and_then(OnboardingState::of)
            .ok_or_else(damaged)?,
        channel: text("channel")
            .and_then(OnboardingChannel::of)
            .ok_or_else(damaged)?,
        masked_phone: text("masked").map(|m| Personal::new(m.to_owned())),
        reason_code: text("reason").map(code).transpose()?,
        created_at: instant(millis("created").ok_or_else(damaged)?)?,
        review_due_at: millis("due").map(instant).transpose()?,
    })
}

impl Pack {
    /// What the pack states for a kind and level.
    pub(crate) fn rule(&self, kind: &str, level: &str) -> Option<&crate::ports::JourneyRule> {
        self.journeys
            .iter()
            .find(|r| r.kind == kind && r.level == level)
    }

    /// Steps that became mandatory since an application started.
    pub(crate) fn added(&self, app: &App) -> Vec<String> {
        self.rule(&kind_word(app.kind), &app.level)
            .map_or_else(Vec::new, |rule| rule.added.clone())
    }
}

/// What the one who captured sees: the state and the step still open (`ONB-055`).
pub(crate) fn state_only(
    mut shown: OnboardingApplication,
    journey: &[OnboardingJourneyStep],
    steps: &[Step],
) -> OnboardingApplication {
    let next = crate::app::next_step(journey, steps);
    shown.masked_phone = None;
    shown.party_id = None;
    shown
        .steps
        .retain(|s| next.is_some_and(|next| s.code.as_str() == next));
    shown
}
