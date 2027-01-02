// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What staff do: decide a case, look at one image, edit and list journeys.

use kit_contract::{Admitted, Approval, Signed, Value, Wire};
use kit_db::RowId;
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{ApplicationId, StaffId};

use crate::advance::{identity_taken, refuse};
use crate::app::{App, code, journey_of, lock_app, row, row_of, steps, stored_journey};
use crate::checks::hex;
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::once::Once;
use crate::ports::{Ports, kind_word};
use crate::queries::{
    AddDecision, AddJourney, AddView, LatestOfCode, ListDocuments, ListJourneys, Moment, PutStep,
    TouchApplication,
};
use crate::rules::{check_journey, in_hex, to_base64};
use crate::views::{etag, view};
use crate::{
    DecideApplicationRequest, DecideApplicationResponse, ListApplicationsRequest,
    ListApplicationsResponse, ListJourneysRequest, ListJourneysResponse, OnboardingDecision,
    OnboardingDocumentKind, OnboardingError, OnboardingFilePart, OnboardingJourney, OnboardingKind,
    OnboardingMediaType, OnboardingState, OpenImageRequest, OpenImageResponse, PutJourneyRequest,
    PutJourneyResponse, op,
};

/// What a viewer gets in one answer.
const SHOWN_PART: usize = 49_152;

fn signed<O: kit_contract::Declared>(admitted: &Admitted<O>) -> Result<&Signed, Fault> {
    let signed = admitted.evidence().signed();
    signed.ok_or_else(|| GeneralError::NotAllowed.into())
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn listed(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListApplications>,
        request: ListApplicationsRequest,
    ) -> Result<ListApplicationsResponse, Fault> {
        let viewer = admitted.principal().name();
        self.applications(ctx, request, &viewer).await
    }

    pub(crate) async fn requirements_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRequirements>,
        request: crate::GetRequirementsRequest,
    ) -> Result<crate::GetRequirementsResponse, Fault> {
        self.requirements(ctx, admitted, request).await
    }

    /// Nobody judges himself, a relative or what he captured; not knowing refuses.
    async fn may_judge(&self, staff: StaffId, app: &App) -> Result<(), Fault> {
        let conflicted = self.ports.conflicted(staff, app.party, app.id).await;
        let captured = app.assisted_by == Some(staff.to_string());
        if conflicted == Some(false) && !captured {
            Ok(())
        } else {
            Err(OnboardingError::DecisionNotAllowed.into())
        }
    }

    pub(crate) async fn decide(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideApplication>,
        request: DecideApplicationRequest,
    ) -> Result<DecideApplicationResponse, Fault> {
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_answer(tx, &once).await? {
            return Ok(first);
        }
        // Who only signs as the second person does not decide.
        if !admitted.holds("wallet.onboarding.decide") {
            return Err(GeneralError::NotAllowed.into());
        }
        let id = request.application_id;
        let app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
        // The second of two decisions at once sees another version (`ONB-038`).
        if request.etag.as_str() != app.version.to_string() {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        if app.state != OnboardingState::Review {
            return Err(OnboardingError::DecisionNotAllowed.into());
        }
        let signed = signed(admitted)?;
        let (first, second) = (signed.staff(), signed.second());
        if second == Some(first) {
            return Err(OnboardingError::DecisionNotAllowed.into());
        }
        if app.two_person {
            admitted.demand(&[Approval::FourEyes, Approval::Reason])?;
            second.ok_or(GeneralError::ApprovalRequired)?;
        }
        self.may_judge(first, &app).await?;
        if let Some(second) = second {
            self.may_judge(second, &app).await?;
        }
        self.apply(tx, app, &request, first).await?;
        let (first, second) = (first.to_string(), second.map(|s| s.to_string()));
        let params = (
            row(id),
            &*first,
            second.as_deref(),
            request.decision.code(),
            request.reason_code.as_str(),
        );
        tx.run::<AddDecision>(params).await?;
        let app = lock_app(tx, id).await?.ok_or(Fault::Damaged("gone"))?;
        let journey = stored_journey(tx, &app).await?;
        let answer = DecideApplicationResponse {
            application: view(&app, &journey, &steps(tx, id).await?, true)?,
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    async fn apply(
        &self,
        tx: &mut Tx<'_>,
        mut app: App,
        request: &DecideApplicationRequest,
        staff: StaffId,
    ) -> Result<(), Fault> {
        app.decided_by = Some(staff.to_string());
        match request.decision {
            OnboardingDecision::Refuse => refuse(tx, app, "review").await,
            OnboardingDecision::Approve => {
                if self.held_elsewhere(tx, &app).await? || identity_taken(tx, &app).await? {
                    return refuse(tx, app, "duplicate").await;
                }
                app.state = OnboardingState::Approved;
                app.reason = None;
                app.save(tx).await?;
                let lifetime = self.pack().await?.settings.application_lifetime;
                tx.run::<TouchApplication>((row(app.id), lifetime)).await?;
                Ok(())
            }
            OnboardingDecision::FurtherStep => {
                let journey = stored_journey(tx, &app).await?;
                let known = |c: &kit_contract::Code| journey.iter().any(|s| s.code == *c);
                if request.step_codes.is_empty() || !request.step_codes.iter().all(known) {
                    return Err(Fault::invalid("step_codes"));
                }
                let lifetime = self.pack().await?.settings.application_lifetime;
                let none: Option<&[u8]> = None;
                for step in &request.step_codes {
                    tx.run::<PutStep>((row(app.id), step.as_str(), "open", none, lifetime))
                        .await?;
                }
                app.state = OnboardingState::Collecting;
                app.screening = None;
                app.decided_by = None;
                app.reason = None;
                app.save(tx).await?;
                tx.run::<TouchApplication>((row(app.id), lifetime)).await?;
                Ok(())
            }
        }
    }

    /// Whether another party holds the identity that the applicant gave; staff have accepted
    /// the proof by approving.
    async fn held_elsewhere(&self, tx: &mut Tx<'_>, app: &App) -> Result<bool, Fault> {
        let party = app.party.ok_or(Fault::Damaged("party"))?;
        let given = steps(tx, app.id).await?;
        let Some(identity) = self.proven(app, &given)? else {
            return Ok(false);
        };
        let holder = self.ports.holder_of(&identity.number, party).await;
        Ok(holder.ok_or(Fault::unanswered())?.is_some())
    }

    async fn allow_view(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        staff: StaffId,
        request: &OpenImageRequest,
    ) -> Result<(RowId, String, String, String), Fault> {
        let id: ApplicationId = request.application_id;
        self.take_key(tx, once).await?;
        let app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
        self.may_judge(staff, &app).await?;
        if app.is_final() || app.has_run_out() {
            return Err(OnboardingError::ApplicationEnded.into());
        }
        let wanted = row_of(request.document_id.as_str()).ok_or(GeneralError::NotFound)?;
        let documents = tx.all::<ListDocuments>((row(id),)).await?;
        let found = documents.into_iter().find(|d| d.0 == wanted);
        let (document, _, kind, media, reference) = found.ok_or(GeneralError::NotFound)?;
        let by = staff.to_string();
        let params = (document, &*by, request.reason_code.as_str());
        tx.run::<AddView>(params).await?;
        Ok((document, kind, media, reference))
    }

    /// One part of one image, marked with its viewer. The first transaction checks the right
    /// and the state and records the view; the store is asked when it has ended (`ONB-027`,
    /// `ARC-024`). A view is recorded also where the image then cannot be shown.
    pub(crate) async fn image(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::OpenImage>,
        request: OpenImageRequest,
    ) -> Result<OpenImageResponse, Fault> {
        let once = self.once(admitted, &request)?;
        let staff = signed(admitted)?.staff();
        let (once, asked) = (&once, &request);
        let viewed = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("onboard.OpenImage"), |tx| {
                Box::pin(async move { self.allow_view(tx, once, staff, asked).await })
            })
            .await?;
        let (document, kind, media, reference) = viewed;
        let sealed = self.ports.get(&reference).await;
        let sealed = sealed.ok_or(Fault::unanswered())?;
        let bound = format!("document:{}", hex(document));
        let plain = self.secrets.open(&bound, &sealed)?;
        // An image that cannot be marked is not shown.
        let marked = self.ports.watermark(&plain, staff);
        let marked = marked.ok_or(OnboardingError::ImageNotUsable)?;
        // No answer is kept: a stored image would outlive its day of deletion.
        let part = shown(&marked, request.position, &kind, &media)?;
        Ok(OpenImageResponse { part })
    }

    pub(crate) async fn journey_put(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutJourney>,
        request: PutJourneyRequest,
    ) -> Result<PutJourneyResponse, Fault> {
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_answer(tx, &once).await? {
            return Ok(first);
        }
        let staff = signed(admitted)?.staff().to_string();
        self.check_put(&request).await?;
        let name = request.code.as_str();
        let latest = tx.optional::<LatestOfCode>((name,)).await?;
        let kind = kind_word(request.kind);
        let level = request.target_level.as_str();
        let version = match (&latest, &request.etag) {
            (None, None) => 1,
            (Some((v, country, k, l)), Some(seen))
                if seen.as_str() == v.to_string()
                    && country == request.country.as_str()
                    && *k == kind
                    && l == level =>
            {
                v.saturating_add(1)
            }
            _ => return Err(GeneralError::ChangedMeanwhile.into()),
        };
        let steps: Vec<Value> = request.steps.iter().map(Wire::write).collect();
        let steps = Value::from(steps).to_string();
        let from = request.effective_from.to_string();
        let params = (
            name,
            version,
            request.country.as_str(),
            &*kind,
            level,
            &*steps,
            &*from,
            &*staff,
        );
        if tx.optional::<AddJourney>(params).await?.is_none() {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        let answer = PutJourneyResponse {
            journey: OnboardingJourney {
                code: request.code.clone(),
                version: u32::try_from(version).map_err(|_| Fault::Damaged("version"))?,
                country: request.country.clone(),
                kind: request.kind,
                target_level: request.target_level.clone(),
                steps: request.steps.clone(),
                effective_from: Some(request.effective_from),
                etag: etag(i64::from(version))?,
            },
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    /// Only a journey that fits the rules of the pack is taken (`ONB-001`).
    async fn check_put(&self, request: &PutJourneyRequest) -> Result<(), Fault> {
        let pack = self.pack().await?;
        let broken = |rule: &str| -> Fault {
            match code(rule) {
                Ok(rule) => OnboardingError::JourneyInvalid { rule }.into(),
                Err(fault) => fault,
            }
        };
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"_.-".contains(&b);
        if request.code.as_str().len() > 64 || !request.code.as_str().bytes().all(plain) {
            return Err(Fault::invalid("code"));
        }
        if request.country.as_str() != pack.country {
            return Err(broken("country"));
        }
        let level = request.target_level.as_str();
        if !pack.levels.iter().any(|l| l == level) {
            return Err(broken("level"));
        }
        if request.effective_from < pack.today {
            return Err(Fault::invalid("effective_from"));
        }
        let rule = pack.rule(&kind_word(request.kind), level);
        let rule = rule.ok_or_else(|| broken("no-rule"))?;
        check_journey(rule, &request.steps).map_err(|name| broken(&name))
    }

    pub(crate) async fn journeys_listed(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListJourneys>,
        request: ListJourneysRequest,
    ) -> Result<ListJourneysResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(20).clamp(1, 100));
        let (version, after) = match &request.page_token {
            Some(token) => token
                .as_str()
                .split_once('~')
                .and_then(|(v, c)| Some((v.parse::<i32>().ok()?, c.to_owned())))
                .ok_or(Fault::invalid("page_token"))?,
            None => (0, String::new()),
        };
        let country = request.country.as_ref().map(kit_contract::Country::as_str);
        let kind = request.kind.map(kind_word);
        let (rows, now) = ctx
            .read_boxed(|rx| {
                let (kind, after) = (kind.as_deref(), after.as_str());
                Box::pin(async move {
                    let params = (country, kind, after, version, size);
                    let rows = rx.all::<ListJourneys>(params).await?;
                    let now = rx.optional::<Moment>(()).await?;
                    Ok::<_, Fault>((rows, now.ok_or(Fault::Damaged("moment"))?.0))
                })
            })
            .await?;
        let journeys: Vec<_> = rows
            .iter()
            .map(|r| journey(&r.0))
            .collect::<Result<_, _>>()?;
        let full = i64::try_from(journeys.len()).is_ok_and(|n| n == size);
        let next_page_token = journeys
            .last()
            .filter(|_| full)
            .map(|j| {
                kit_contract::Token::parse(&format!("{}~{}", j.version, j.code.as_str()))
                    .map_err(|_| Fault::Damaged("token"))
            })
            .transpose()?;
        Ok(ListJourneysResponse {
            journeys,
            next_page_token,
            as_of: crate::app::instant(now)?,
        })
    }
}

fn shown(
    image: &[u8],
    position: u32,
    kind: &str,
    media: &str,
) -> Result<OnboardingFilePart, Fault> {
    let place = usize::try_from(position).map_err(|_| Fault::invalid("position"))?;
    let part = image.chunks(SHOWN_PART).nth(place);
    let part = part.ok_or(Fault::invalid("position"))?;
    let first = position == 0;
    let sum = in_hex(aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, image).as_ref());
    Ok(OnboardingFilePart {
        position,
        content: kit_contract::Base64::parse(&to_base64(part))
            .map_err(|_| Fault::Damaged("base64"))?,
        kind: OnboardingDocumentKind::of(kind).filter(|_| first),
        media_type: OnboardingMediaType::of(media).filter(|_| first),
        size: u64::try_from(image.len()).ok().filter(|_| first),
        sha256: first
            .then(|| kit_contract::Hash::parse(&sum).map_err(|_| Fault::Damaged("hash")))
            .transpose()?,
    })
}

fn journey(json: &str) -> Result<OnboardingJourney, Fault> {
    let damaged = || Fault::Damaged("journey");
    let v: Value = serde_json::from_str(json).map_err(|_| damaged())?;
    let text = |name: &str| v.get(name).and_then(Value::as_str).ok_or_else(damaged);
    let version = v
        .get("version")
        .and_then(Value::as_i64)
        .ok_or_else(damaged)?;
    let steps = v.get("steps").ok_or_else(damaged)?.to_string();
    let kind = format!("ONBOARDING_KIND_{}", text("kind")?.to_ascii_uppercase());
    Ok(OnboardingJourney {
        code: code(text("code")?)?,
        version: u32::try_from(version).map_err(|_| damaged())?,
        country: kit_contract::Country::parse(text("country")?).map_err(|_| damaged())?,
        kind: OnboardingKind::accept(Value::from(kind)).map_err(|_| damaged())?,
        target_level: code(text("level")?)?,
        steps: journey_of(&steps)?,
        effective_from: Some(kit_ids::BusinessDate::parse(text("from")?).map_err(|_| damaged())?),
        etag: etag(version)?,
    })
}
