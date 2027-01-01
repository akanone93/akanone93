// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Minors and organisations (`ONB-060` to `ONB-063`): another person acts, and is proven.

use kit_contract::{Admitted, Channel, Code, Value, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, PartyId};

use crate::app::{App, lock_app, row, steps};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::{Notice, Pack, Ports};
use crate::queries::{CountAttempt, FindJourney, Grown, ProvenPersons, PutStep, SetAdultOn};
use crate::start::NewApplication;
use crate::{
    OnboardingError, OnboardingFilePart, OnboardingOrganisation, OnboardingRelatedPersons,
    OnboardingState, StartRequest, StartResponse, Within, op,
};

/// The steps without which no organisation is registered.
const OF_AN_ORGANISATION: &[&str] = &["organisation_data", "owners", "representatives"];

/// Minors taken in one round.
const PAGE: i64 = 100;

/// The signed-in customer who acts in the app.
fn acting(admitted: &Admitted<op::Start>) -> Result<PartyId, Fault> {
    let principal = admitted.principal();
    if principal.channel() != Channel::App || principal.acting_for().is_some() {
        return Err(GeneralError::NotAllowed.into());
    }
    Ok(principal.party().ok_or(GeneralError::NotAuthenticated)?)
}

/// Keyed hashes of identity numbers, as hex.
pub(crate) fn list(of: &Value, name: &str) -> Vec<String> {
    let found = of.get(name).and_then(Value::as_array);
    let found = found.map_or(&[][..], Vec::as_slice);
    found
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

impl<P: Ports> OnboardingModule<P> {
    /// The guardian of a minor: signed in, proven, and only where the country allows minors.
    pub(crate) async fn guardian(
        &self,
        admitted: &Admitted<op::Start>,
        pack: &Pack,
    ) -> Result<PartyId, Fault> {
        if pack.minor.is_none() || admitted.principal().party().is_none() {
            return Err(OnboardingError::AgeNotAllowed.into());
        }
        let guardian = acting(admitted)?;
        match self.ports.guardian_proven(guardian, None).await {
            Some(true) => Ok(guardian),
            Some(false) => Err(OnboardingError::AgeNotAllowed.into()),
            None => Err(Fault::unanswered()),
        }
    }

    /// The relation `guardian_of`, once the guardian is still proven (`ONB-060`).
    pub(crate) async fn relate(&self, app: &App, minor: PartyId) -> Result<Option<()>, Fault> {
        let guardian = app.acting.as_deref().map(PartyId::parse);
        let guardian = guardian.and_then(Result::ok);
        let guardian = guardian.ok_or(Fault::Damaged("guardian"))?;
        if self.ports.guardian_proven(guardian, Some(minor)).await != Some(true) {
            return Ok(None);
        }
        Ok(self.ports.add_guardian(guardian, minor).await)
    }

    /// Keeps the day on which the minor comes of age.
    pub(crate) async fn note_adulthood(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        app: &App,
    ) -> Result<(), Fault> {
        let done = steps(tx, app.id).await?;
        let mut born = self.proven(app, &done)?.map(|i| i.date_of_birth);
        if born.as_deref().is_none_or(str::is_empty) {
            born = self.typed_birth(app.id, &done)?;
        }
        let born = born.ok_or(Fault::Damaged("birth"))?;
        let rule = pack.minor.ok_or(Fault::unanswered())?;
        let params = (row(app.id), &*born, i32::from(rule.guardian_below));
        tx.run::<SetAdultOn>(params).await?;
        Ok(())
    }

    fn typed_birth(
        &self,
        id: ApplicationId,
        done: &[crate::app::Step],
    ) -> Result<Option<String>, Fault> {
        let data = done.iter().find(|s| s.code == "personal_data");
        let Some(data) = data.and_then(|s| s.data.as_deref()) else {
            return Ok(None);
        };
        let written = self
            .secrets
            .open_text(&format!("step:{id}:personal_data"), data)?;
        let value: Value = serde_json::from_str(&written).map_err(|_| Fault::Damaged("person"))?;
        let born = value.get("dateOfBirth").and_then(Value::as_str);
        Ok(born.map(str::to_owned))
    }

    /// Tells those who came of age that the steps of an adult are missing, once (`ONB-062`).
    pub(crate) async fn grown_up(&self, ctx: &mut Context, pack: &Pack) -> Result<(), Fault> {
        let today = pack.today.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.related",
            "grown_up 1",
            Moment::BeforeChange,
        ));
        let grown = ctx
            .transaction_boxed(Cause::job("onboarding.Sweep"), |tx| {
                let today = today.as_str();
                Box::pin(async move { Ok::<_, Fault>(tx.all::<Grown>((today, PAGE)).await?) })
            })
            .await?;
        for (party,) in grown {
            let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            self.ports.notify_party(party, Notice::AdultSteps).await;
        }
        Ok(())
    }

    /// An application for an organisation by a person who is signed in (`ONB-063`).
    pub(crate) async fn start_organisation(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Start>,
        request: &StartRequest,
    ) -> Result<StartResponse, Fault> {
        let kind = request.kind;
        let holder = acting(admitted)?.to_string();
        let device = admitted.principal().device();
        let device = device.ok_or(GeneralError::NotAllowed)?.id.to_string();
        let once = self.once(admitted, request)?;
        if let Some(first) = self.first_of(ctx, &once).await? {
            return Ok(first);
        }
        let pack = self.pack().await?;
        let level = request.target_level.as_str();
        if !pack.levels.iter().any(|l| l == level) {
            return Err(Fault::invalid("target_level"));
        }
        let id = ApplicationId::new(&*self.clock, &*self.random);
        let (pack, once) = (&pack, &once);
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.related",
            "start_organisation 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.Start"), |tx| {
            let (holder, device) = (holder.as_str(), device.as_str());
            Box::pin(async move {
                if let Some(first) = self.first_answer(tx, once).await? {
                    return Ok::<_, Fault>(first);
                }
                let new = NewApplication {
                    id,
                    kind,
                    acting: Some(holder),
                    party: None,
                    phone: None,
                    device: Some(device),
                    level,
                    channel: "app",
                };
                // One open application of a kind for a person.
                if !self.add(tx, pack, new).await? {
                    return Err(GeneralError::NotAllowed.into());
                }
                let next_step = self.enter_organisation(tx, pack, id).await?;
                let answer = StartResponse {
                    application_id: id,
                    next_step,
                    code_expires_at: None,
                };
                self.keep_answer(tx, once, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// The sign-in stands for the phone proof; a journey without the look-up, the owners and
    /// the representatives registers nobody.
    async fn enter_organisation(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        id: ApplicationId,
    ) -> Result<Code, Fault> {
        let mut app = lock_app(tx, id).await?.ok_or(Fault::Damaged("new"))?;
        let params = (app.journey.as_str(), app.journey_version);
        let found = tx.optional::<FindJourney>(params).await?;
        let journey = crate::app::journey_of(&found.ok_or(Fault::Damaged("journey"))?.0)?;
        let holds = |wanted: &&str| {
            journey
                .iter()
                .any(|s| s.code.as_str() == *wanted && !s.optional)
        };
        if !OF_AN_ORGANISATION.iter().all(holds) {
            return Err(Fault::invalid("kind"));
        }
        let none: Option<&[u8]> = None;
        let lifetime = pack.settings.application_lifetime;
        let params = (row(id), "phone", "done", none, lifetime);
        tx.run::<PutStep>(params).await?;
        app.state = OnboardingState::Collecting;
        app.save(tx).await?;
        let next = crate::app::next_step(&journey, &steps(tx, id).await?);
        crate::app::code(next.ok_or(Fault::Damaged("journey"))?)
    }

    /// The application of an organisation, or a refusal of the step for another kind.
    async fn organisation_app(&self, ctx: &mut Context, id: ApplicationId) -> Result<App, Fault> {
        let found = self.whole(ctx, id).await?;
        let (app, ..) = found.ok_or(GeneralError::NotFound)?;
        if app.of_organisation() {
            Ok(app)
        } else {
            Err(Fault::invalid("step_code"))
        }
    }

    pub(crate) async fn organisation_step(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        data: &OnboardingOrganisation,
    ) -> Result<(), Fault> {
        let app = self.organisation_app(ctx, id).await?;
        let holder = app.acting.ok_or(Fault::Damaged("acting"))?;
        let number = data.registration_number.reveal_for(&Within).clone();
        let country = data.country.write();
        let country = country.as_str().ok_or(Fault::invalid("country"))?;
        self.served(country, None).await?;
        self.count_look_up(ctx, pack, &holder).await?;
        let found = self.ports.look_up_business(&number, country).await;
        let found = found.ok_or(OnboardingError::CheckNotAvailable)?;
        let business = found.filter(|b| !b.owners.is_empty() && !b.representatives.is_empty());
        let business = business.ok_or(Fault::invalid("registration_number"))?;
        let hashed = |numbers: &[String]| -> Result<Vec<String>, Fault> {
            numbers
                .iter()
                .map(|n| Ok(crate::rules::in_hex(&self.identity_hash(n)?)))
                .collect()
        };
        let written = serde_json::json!({
            "registrationNumber": number, "country": country,
            "owners": hashed(&business.owners)?,
            "representatives": hashed(&business.representatives)?,
        });
        let party = self.ports.organisation(id, &business.name).await;
        let party = party.ok_or(Fault::unanswered())?;
        let written = written.to_string();
        self.store(ctx, pack, id, "organisation_data", &written, Some(party))
            .await
    }

    /// A register is not asked without end, so that nobody reads it through this module.
    async fn count_look_up(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        holder: &str,
    ) -> Result<(), Fault> {
        let key = self.secrets.hash("business", &[holder.as_bytes()])?;
        let day = pack.today.to_string();
        let max = pack.settings.max_attempts;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.related",
            "count_look_up 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            let day = day.as_str();
            Box::pin(async move {
                let params = (&key.as_bytes()[..], day, "business", max);
                let counted = tx.optional::<CountAttempt>(params).await?;
                if counted.is_some_and(|c| c.0) {
                    Ok::<_, Fault>(())
                } else {
                    Err(OnboardingError::CheckLimit.into())
                }
            })
        })
        .await
    }

    /// Every owner or representative that the register names has passed the checks of a
    /// person; who registers is one of the representatives.
    pub(crate) async fn persons_step(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
        given: &OnboardingRelatedPersons,
    ) -> Result<(), Fault> {
        let app = self.organisation_app(ctx, id).await?;
        let holder = app.acting.clone().ok_or(Fault::Damaged("acting"))?;
        let named = self.named(ctx, id, step).await?;
        let ids: Vec<RowId> = given.application_ids.iter().map(|a| row(*a)).collect();
        if ids.is_empty() || ids.len() > 100 {
            return Err(Fault::invalid("application_ids"));
        }
        let persons = ctx
            .read_boxed(|rx| {
                let ids = &ids;
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ProvenPersons>((ids,)).await?) })
            })
            .await?;
        let covered = |hash: &String| persons.iter().any(|p| p.1 == *hash);
        let own = step != "representatives"
            || persons
                .iter()
                .any(|p| p.0 == holder && named.contains(&p.1));
        if !own || !named.iter().all(covered) {
            return Err(Fault::invalid("application_ids"));
        }
        let written = given.write().to_string();
        self.store(ctx, pack, id, step, &written, None).await
    }

    /// Whom the register named, from the stored look-up.
    async fn named(
        &self,
        ctx: &mut Context,
        id: ApplicationId,
        step: &str,
    ) -> Result<Vec<String>, Fault> {
        let found = self.whole(ctx, id).await?;
        let (.., done) = found.ok_or(GeneralError::NotFound)?;
        let data = done.iter().find(|s| s.code == "organisation_data");
        let data = data.and_then(|s| s.data.as_deref());
        let data = data.ok_or(OnboardingError::StepOrder)?;
        let bound = format!("step:{id}:organisation_data");
        let written = self.secrets.open_text(&bound, data)?;
        let value: Value =
            serde_json::from_str(&written).map_err(|_| Fault::Damaged("organisation"))?;
        let named = list(&value, step);
        if named.is_empty() {
            return Err(Fault::Damaged("organisation"));
        }
        Ok(named)
    }

    /// A paper of the organisation, stored for the person of the staff who decides.
    pub(crate) async fn paper_step(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        part: &OnboardingFilePart,
    ) -> Result<(), Fault> {
        self.organisation_app(ctx, id).await?;
        let step = "organisation_documents";
        let Some(file) = self.upload(ctx, pack, id, step, part).await? else {
            return Ok(());
        };
        self.keep_document(ctx, id, step, file, "applicant").await?;
        self.store(ctx, pack, id, step, "{}", None).await
    }
}
