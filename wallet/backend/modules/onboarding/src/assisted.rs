// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Capture for another person (`ONB-053` to `ONB-056`). Who captures gives data and nothing
//! else: the number, the terms and the PIN come from the applicant's own phone.

use kit_contract::{Admitted, Caller, Declared, Refusal, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, OutletId, PartyId};

use crate::app::{App, application_of, code, instant, read_app, row};
use crate::fault::{Fault, refusal};
use crate::module::OnboardingModule;
use crate::ports::{Pack, Ports};
use crate::queries::{CapturedOn, CountAttempt, FindOpen, FirstUse, SetCaptured};
use crate::start::NewApplication;
use crate::{
    OnboardingError, OnboardingEvent, OnboardingFirstUsed, OnboardingKind, OnboardingState,
    StartAssistedRequest, StartAssistedResponse, Within, op,
};

/// The steps that agent or staff may give for the applicant: data, never an act of his own.
const CAPTURED_STEPS: &[&str] = &[
    "personal_data",
    "document",
    "register",
    "face",
    "address",
    "occupation_funds",
    "tax_residence",
];

/// The person who captures.
struct Capturer {
    by: String,
    agent: Option<PartyId>,
    outlet: Option<OutletId>,
    device: Option<String>,
    channel: &'static str,
}

fn capturer<O: Declared>(admitted: &Admitted<O>) -> Result<Capturer, Fault> {
    let principal = admitted.principal();
    let device = principal.device().map(|d| d.id.to_string());
    match principal.caller() {
        Caller::Agent => Ok(Capturer {
            by: principal.name(),
            agent: Some(principal.party().ok_or(GeneralError::NotAuthenticated)?),
            outlet: None,
            // Without the device of the agent it could not be told from the applicant's.
            device: Some(device.ok_or(GeneralError::NotAllowed)?),
            channel: "app",
        }),
        Caller::Staff => Ok(Capturer {
            by: principal.name(),
            agent: None,
            outlet: None,
            device,
            channel: "ops",
        }),
        _ => Err(GeneralError::NotAllowed.into()),
    }
}

/// An outlet where the agent does not work is somebody else's (`WLT-0004`).
fn at_outlet(answer: Option<bool>) -> Result<(), Fault> {
    match answer {
        Some(true) => Ok(()),
        Some(false) => Err(GeneralError::NotFound.into()),
        None => Err(Fault::unanswered()),
    }
}

/// Nobody captures for a number of his own.
fn not_own(answer: Option<bool>) -> Result<(), Fault> {
    match answer {
        Some(false) => Ok(()),
        Some(true) => Err(GeneralError::NotAllowed.into()),
        None => Err(Fault::unanswered()),
    }
}

/// What one `StartAssisted` stores.
struct Capture {
    who: Capturer,
    pack: Pack,
    id: ApplicationId,
    level: String,
    phone: String,
    place: Vec<u8>,
}

impl<P: Ports> OnboardingModule<P> {
    /// Whether the caller captures for somebody else; if so, whether he may give this step.
    pub(crate) async fn capturing<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        id: ApplicationId,
        step: &str,
    ) -> Result<bool, Fault> {
        if admitted.principal().caller() == Caller::Customer {
            return Ok(false);
        }
        let who = capturer(admitted)?;
        let app = ctx
            .read_boxed(|rx| Box::pin(async move { read_app(rx, id).await }))
            .await?;
        let app = app.filter(|app| app.assisted_by.as_deref() == Some(&who.by));
        let app = app.ok_or(GeneralError::NotFound)?;
        if !CAPTURED_STEPS.contains(&step) {
            return Err(GeneralError::NotAllowed.into());
        }
        if let Some(agent) = who.agent {
            let outlet = app.outlet.as_deref();
            let outlet = outlet.and_then(|o| OutletId::parse(o).ok());
            let outlet = outlet.ok_or(Fault::Damaged("outlet"))?;
            at_outlet(self.ports.works_at(agent, outlet).await)?;
        }
        Ok(true)
    }

    /// Refuses the applicant's part from the device or person of who captured (`ONB-054`).
    pub(crate) async fn own_phone(
        &self,
        tx: &mut Tx<'_>,
        app: &App,
        device: &str,
        party: Option<PartyId>,
    ) -> Result<(), Fault> {
        let Some(by) = app.assisted_by.as_deref() else {
            return Ok(());
        };
        let itself = party.is_some_and(|p| p.to_string() == by);
        let params = (device, by, app.outlet.as_deref());
        if itself || tx.optional::<CapturedOn>(params).await?.is_some() {
            return Err(GeneralError::NotAllowed.into());
        }
        Ok(())
    }

    pub(crate) async fn capture(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartAssisted>,
        request: StartAssistedRequest,
    ) -> Result<StartAssistedResponse, Fault> {
        let mut who = capturer(admitted)?;
        if request.kind != OnboardingKind::NewCustomer {
            return Err(GeneralError::FeatureDisabled.into());
        }
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_of(ctx, &once).await? {
            return Ok(first);
        }
        let phone = request.phone.reveal_for(&Within).clone();
        if !crate::rules::is_phone(&phone) {
            return Err(Fault::invalid("phone"));
        }
        let pack = self.pack().await?;
        let level = request.target_level.as_str().to_owned();
        if !pack.levels.contains(&level) {
            return Err(Fault::invalid("target_level"));
        }
        let place = request.place.as_ref().ok_or(Fault::invalid("place"))?;
        if let Some(agent) = who.agent {
            let outlet = request.outlet_id.ok_or(Fault::invalid("outlet_id"))?;
            at_outlet(self.ports.works_at(agent, outlet).await)?;
        }
        who.outlet = request.outlet_id;
        let own = self.ports.own_number(&who.by, who.outlet, &phone).await;
        not_own(own)?;
        let id = ApplicationId::new(&*self.clock, &*self.random);
        let written = place.write().to_string();
        let capture = Capture {
            place: self
                .secrets
                .seal(&format!("place:{id}"), written.as_bytes())?,
            who,
            pack,
            id,
            level,
            phone,
        };
        let (capture, once) = (&capture, &once);
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.assisted",
            "capture 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.StartAssisted"), |tx| {
            Box::pin(async move {
                if let Some(first) = self.first_answer(tx, once).await? {
                    return Ok::<_, Fault>(first);
                }
                let answer = self.captured(tx, capture).await?;
                self.keep_answer(tx, once, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    async fn captured(
        &self,
        tx: &mut Tx<'_>,
        capture: &Capture,
    ) -> Result<StartAssistedResponse, Fault> {
        let Capture { who, pack, id, .. } = capture;
        let id = *id;
        // The row of the counter is locked, so requests at once are counted one by one.
        let key = self.secrets.hash("assisted", &[who.by.as_bytes()])?;
        let day = pack.today.to_string();
        let max = pack.settings.assisted_per_day;
        let params = (&key.as_bytes()[..], &*day, "assisted", max);
        let counted = tx.optional::<CountAttempt>(params).await?;
        if !counted.is_some_and(|c| c.0) {
            return Err(OnboardingError::AssistedLimit.into());
        }
        let hash = self.secrets.hash("phone", &[capture.phone.as_bytes()])?;
        let kind = OnboardingKind::NewCustomer.code();
        let open = tx
            .optional::<FindOpen>((&hash.as_bytes()[..], kind))
            .await?;
        // An application that is open for the number is not taken over, and not shown.
        if open.map(|o| application_of(o.0)).transpose()?.is_some() {
            return Err(GeneralError::NotAllowed.into());
        }
        let sealed = self
            .secrets
            .seal(&format!("phone:{id}"), capture.phone.as_bytes())?;
        let masked = crate::rules::masked(&capture.phone);
        let new = NewApplication {
            id,
            kind: OnboardingKind::NewCustomer,
            acting: None,
            party: None,
            phone: Some((&sealed, &hash.as_bytes()[..], masked)),
            device: None,
            level: &capture.level,
            channel: who.channel,
        };
        if !self.add(tx, pack, new).await? {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        let outlet = who.outlet.map(|o| o.to_string());
        let params = (
            row(id),
            who.by.as_str(),
            outlet.as_deref(),
            &*capture.place,
            who.device.as_deref(),
            pack.settings.handover_lifetime,
        );
        let until = tx.optional::<SetCaptured>(params).await?;
        Ok(StartAssistedResponse {
            application_id: id,
            state: OnboardingState::Started,
            next_step: Some(code("phone")?),
            handover_until: instant(until.ok_or(Fault::Damaged("handover"))?.0)?,
        })
    }

    /// A first completed movement of this party (`movement`). An assisted customer is told of
    /// once, with the outlet (`ONB-056`); a repeat finds nothing.
    ///
    /// # Errors
    /// A failure of the database; the event is delivered again.
    pub async fn movement_completed(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), Refusal<OnboardingError>> {
        let holder = party.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.assisted",
            "movement_completed 1",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::event("movement.completed"), |tx| {
                let holder = holder.as_str();
                Box::pin(async move {
                    let found: Option<(RowId, String)> = tx.optional::<FirstUse>((holder,)).await?;
                    let Some((id, outlet)) = found else {
                        return Ok::<_, Fault>(());
                    };
                    let event = OnboardingFirstUsed {
                        party_id: party,
                        outlet_id: OutletId::parse(&outlet)
                            .map_err(|_| Fault::Damaged("outlet"))?,
                        application_id: application_of(id)?,
                    };
                    let id = event.application_id;
                    kit_events::write(tx, id, &OnboardingEvent::FirstUsed(event)).await?;
                    Ok(())
                })
            })
            .await;
        done.map_err(refusal)
    }
}
