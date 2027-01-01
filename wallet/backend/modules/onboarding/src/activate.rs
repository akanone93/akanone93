// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Activation of an approved application. Each step asks the others outside any transaction,
//! so a stopped program goes on where it was.

use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{ApplicationId, PartyId};

use crate::app::{App, Step, is_done, lock_app, row};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::{Notice, Pack, Ports};
use crate::queries::{DropParts, KeepLevelBefore, PutStep};
use crate::rules::higher;
use crate::{OnboardingError, OnboardingJourneyStep, OnboardingKind, OnboardingState, tell};

/// The purpose of a picture of a face that somebody checks (consent.md §15).
const FACE_CHECK: &str = "biometric_check";

impl<P: Ports> OnboardingModule<P> {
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
        let Some(party) = app.party else {
            return Ok(());
        };
        // A level taken for a missed review does not come back through an upgrade.
        if app.kind == OnboardingKind::Upgrade && self.review_missed(ctx, party).await? {
            return Ok(());
        }
        let Some(before) = self.ports.level_of(party).await else {
            return Ok(());
        };
        let Some(before) = level_before(&self.boundaries, ctx, id, before).await? else {
            return Ok(());
        };
        if app.of_organisation() {
            // No level, PIN or wallet: the contract decides what an organisation gets.
            if self.ports.activate(party).await.is_some()
                && self
                    .complete(ctx, pack, id, &journey, None, (&before, false))
                    .await?
            {
                self.ports.notify(id, Notice::Completed).await;
            }
            return Ok(());
        }
        // Who is a customer already needs no PIN, terms or wallet again for a link.
        let new = match app.kind {
            OnboardingKind::Upgrade => false,
            OnboardingKind::LinkCustomer => !higher(&pack.levels, "level0", &before),
            _ => true,
        };
        // An assisted applicant registers the own phone, whatever channel captured.
        let device = (app.channel != "app" && app.assisted_by.is_none()) || app.registered;
        if new && !(app.pin && device && is_done(&steps, "terms")) {
            return Ok(());
        }
        let raises =
            app.kind != OnboardingKind::LinkCustomer || higher(&pack.levels, &before, &app.level);
        if self.ports.activate(party).await.is_none()
            || (raises && self.ports.set_level(party, &app.level).await.is_none())
            || self.record_link(&app, party).await?.is_none()
        {
            return Ok(());
        }
        if new
            && self
                .record_consents(&app, party, &steps, true)
                .await?
                .is_none()
        {
            return Ok(());
        }
        if app.kind == OnboardingKind::Minor && self.relate(&app, party).await?.is_none() {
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
            .complete(ctx, pack, id, &journey, wallet, (&before, raises))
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

    /// Whoever asks somebody else about a person rests on the contract with that person: the
    /// acceptance stands with `consent` before the first look-up (`CNS-001`, `ONB-042`). A
    /// picture of a face is neither kept nor checked without the consent of its person
    /// (`IDN-024`); who does not give it is helped at an outlet. The same record again is one.
    pub(crate) async fn allowed_to_ask(
        &self,
        ctx: &mut Context,
        id: ApplicationId,
        step: &str,
    ) -> Result<(), Fault> {
        let (app, _, steps) = self.whole(ctx, id).await?.ok_or(GeneralError::NotFound)?;
        // Who is linked or raised has accepted the terms where the customer was made; an
        // organisation has a contract of its own.
        let new = matches!(
            app.kind,
            OnboardingKind::NewCustomer | OnboardingKind::Minor
        );
        let face = step == "face";
        if !new && !face {
            return Ok(());
        }
        let party = app.party.ok_or(OnboardingError::StepOrder)?;
        if new && !is_done(&steps, "terms") {
            return Err(OnboardingError::StepOrder.into());
        }
        let recorded = self.record_consents(&app, party, &steps, face).await?;
        recorded.ok_or_else(Fault::unanswered)?;
        if !face {
            return Ok(());
        }
        match self.ports.agreed(party, FACE_CHECK).await {
            Some(true) => Ok(()),
            Some(false) => Err(OnboardingError::RemoteCheckNotPossible.into()),
            None => Err(Fault::unanswered()),
        }
    }

    /// The terms in the version accepted, and with `all` each consent by itself (`ONB-042`).
    async fn record_consents(
        &self,
        app: &App,
        party: PartyId,
        steps: &[Step],
        all: bool,
    ) -> Result<Option<()>, Fault> {
        let read = |code: &str| {
            let data = steps.iter().find(|s| s.code == code);
            let Some(data) = data.and_then(|s| s.data.as_deref()) else {
                return Ok(kit_contract::Value::Null);
            };
            let bound = format!("step:{}:{code}", app.id);
            let written = self.secrets.open_text(&bound, data)?;
            serde_json::from_str(&written).map_err(|_| Fault::Damaged("consent"))
        };
        let chosen = read("language")?;
        let language = chosen.get("language").and_then(kit_contract::Value::as_str);
        let terms = read("terms")?;
        let mut given = Vec::new();
        if let Some(version) = terms.get("termsVersion") {
            given.push(("terms", version.as_str().ok_or(Fault::Damaged("consent"))?));
        }
        let consents = if all {
            read("consents")?
        } else {
            kit_contract::Value::Null
        };
        let texts = |field: &str| {
            let list = consents.get(field).and_then(kit_contract::Value::as_array);
            list.map_or(&[][..], Vec::as_slice)
                .iter()
                .map(kit_contract::Value::as_str)
        };
        let mut versions = texts("textVersions");
        for purpose in texts("purposes") {
            // A consent without its version was given before the step asked for it: it is none.
            if let (Some(purpose), Some(Some(version))) = (purpose, versions.next()) {
                given.push((purpose, version));
            }
        }
        for (purpose, version) in given {
            let done = self.ports.give(party, app.id, language, purpose, version);
            if done.await.is_none() {
                return Ok(None);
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
        (before, raises): (&str, bool),
    ) -> Result<bool, Fault> {
        let lifetime = pack.settings.application_lifetime;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.activate",
            "complete 1",
            Moment::BeforeChange,
        ));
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
                if app.kind != OnboardingKind::Upgrade && !app.of_organisation() {
                    let party = app.party.ok_or(Fault::Damaged("party"))?;
                    self.schedule_review(tx, pack, id, party).await?;
                }
                if app.kind == OnboardingKind::Minor {
                    self.note_adulthood(tx, pack, &app).await?;
                }
                tell::completed(tx, &app, before, raises).await?;
                Ok(true)
            })
        })
        .await
    }
}

/// Keeps the level before it is changed: after a stop the changed level is not taken for it.
async fn level_before(
    bounds: &Boundaries,
    ctx: &mut Context,
    id: ApplicationId,
    now: String,
) -> Result<Option<String>, Fault> {
    bounds.step_boundary(Boundary::new(
        "onboarding.activate",
        "level_before 1",
        Moment::BeforeChange,
    ));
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
