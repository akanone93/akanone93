// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keeping, taking back and lifting a stop, and the lift that acts.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Approval, Evidence, Principal, Strength};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, DeviceId, PartyId, SessionId, StaffId};

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::{LiftContent, Ports, ServiceLevel};
use crate::queries::{BeginLift, Keep, StopRow, UseApproval};
use crate::steps::Which;
use crate::stop::{Saved, hold};
use crate::tell::tell;
use crate::view::{Stop, stop};
use crate::{
    KeepStopRequest, KeepStopResponse, LiftEmergencyStopRequest, LiftEmergencyStopResponse,
    TrustError, TrustEvent, TrustLiftWay, TrustStopBy, TrustStopLiftRequested, TrustStopState, op,
};

const KEEP: &str = "trust.KeepStop";
const LIFT: &str = "trust.LiftEmergencyStop";

/// A lift that has passed its checks and is to be saved.
struct Begin {
    party: PartyId,
    way: TrustLiftWay,
    wait: Duration,
    /// The stop that was looked at; another one is refused.
    seen: Option<i64>,
    person: Option<PartyId>,
    device: Option<DeviceId>,
    approval: Option<(ApprovalId, Strength, String, SessionId)>,
    face: Option<String>,
    staff: Option<(StaffId, StaffId)>,
}

fn strength(strength: Strength) -> &'static str {
    match strength {
        Strength::Approve => "approve",
        Strength::ApprovePlus => "approve_plus",
    }
}

/// The session and confirmation of the person who asks.
pub(crate) fn confirmed(
    principal: &Principal,
) -> Result<(SessionId, PartyId, &kit_contract::Approved), Fault> {
    match principal.evidence() {
        Evidence::Approval(session, approved) => Ok((session.id(), session.party(), approved)),
        _ => Err(Fault::General(GeneralError::ApprovalRequired)),
    }
}

/// The stop that a lift needs: there, and no lift running.
fn liftable(found: Option<Stop>) -> Result<Stop, Fault> {
    match found {
        Some(stop) if stop.state == TrustStopState::Active => Ok(stop),
        Some(stop) if stop.state == TrustStopState::Lifting => Err(TrustError::LiftWaiting.into()),
        _ => Err(TrustError::NoStop.into()),
    }
}

async fn begin(tx: &mut Tx<'_>, lift: &Begin) -> Result<(), Fault> {
    let party = row(lift.party.to_bytes());
    hold(tx, party).await?;
    let found = liftable(stop(tx.optional::<StopRow>((party,)).await?)?)?;
    if lift.seen.is_some_and(|seen| seen != found.no) {
        return Err(Fault::General(GeneralError::ChangedMeanwhile));
    }
    let approval = lift.approval.as_ref();
    let id = approval.map(|a| row(a.0.to_bytes()));
    if let Some(id) = id
        && tx.run::<UseApproval>((id, "lift")).await? != 1
    {
        return Err(Fault::General(GeneralError::ApprovalRequired));
    }
    let wait = i64::try_from(lift.wait.as_secs()).map_err(|_| Fault::Damaged("wait"))?;
    let params = (
        party,
        found.no,
        lift.way.code(),
        wait,
        lift.person.map(|p| row(p.to_bytes())),
        lift.device.map(|d| row(d.to_bytes())),
        id,
        approval.map(|a| strength(a.1)),
        approval.map(|a| a.2.as_str()),
        approval.map(|a| row(a.3.to_bytes())),
        lift.face.as_deref(),
        lift.staff.map(|s| row(s.0.to_bytes())),
        lift.staff.map(|s| row(s.1.to_bytes())),
    );
    let (acts_at,) = tx
        .optional::<BeginLift>(params)
        .await?
        .ok_or(Fault::Damaged("lift"))?;
    let event = TrustEvent::StopLiftRequested(TrustStopLiftRequested {
        party_id: lift.party,
        device_id: lift.device,
        acts_at: acts_at.0,
    });
    tell(tx, lift.party, event).await
}

/// `TRS-084`: a lift and a looser choice need a level that is known and permits them.
pub(crate) fn permits_loosening(level: Option<ServiceLevel>) -> Result<(), Fault> {
    match level {
        Some(ServiceLevel::Normal | ServiceLevel::Tightened) => Ok(()),
        Some(_) => Err(Fault::General(GeneralError::ReducedService)),
        None => Err(Fault::unanswered()),
    }
}

impl<P: Ports> TrustModule<P> {
    /// `TRS-084`: a lift needs a service level that is known and permits it.
    pub(crate) async fn level_permits_lift(&self) -> Result<(), Fault> {
        permits_loosening(self.ask(self.ports.service_level()).await)
    }

    /// `TRS-019`: the phone is older than the stop, and neither cooling nor quiet.
    pub(crate) async fn phone_stands(
        &self,
        person: PartyId,
        device: Option<DeviceId>,
        stopped_at: Option<kit_db::At>,
    ) -> Result<(), Fault> {
        let device = device.ok_or(TrustError::DeviceTooNew)?;
        let standing = self.ask(self.ports.phone_standing(person, device)).await;
        let standing = standing.ok_or_else(Fault::unanswered)?;
        let later = stopped_at.is_some_and(|at| standing.registered_at >= at.0);
        if later || standing.cooling_off || standing.quiet {
            return Err(TrustError::DeviceTooNew.into());
        }
        Ok(())
    }

    /// Whether the confirmation was given over this lift of this stop.
    async fn gives(&self, ask: LiftContent) -> Result<(), Fault> {
        match self.ask(self.ports.confirms_lift(&ask)).await {
            Some(true) => Ok(()),
            Some(false) => Err(Fault::General(GeneralError::ApprovalRequired)),
            None => Err(Fault::unanswered()),
        }
    }

    pub(crate) async fn keep_or_undo(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::KeepStop>,
        request: KeepStopRequest,
    ) -> Result<KeepStopResponse, Fault> {
        let principal = admitted.principal();
        if request.undo {
            // Without any sign-in the answer is the same: the undo needs an approval.
            let approve = admitted.demand(&[Approval::ApprovePlus]);
            approve.map_err(|_| Fault::General(GeneralError::ApprovalRequired))?;
        }
        let (party, _) = self.whose(principal, request.party_id).await?;
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        if let Some(first) = self.claim(ctx, &once, KEEP).await? {
            return Ok(first);
        }
        let done = if !request.undo {
            self.keep(ctx, party).await
        } else if once.has_begun_lift(ctx).await? {
            self.run_lift(ctx, row(party.to_bytes())).await
        } else {
            self.undo(ctx, principal, party, &once).await
        };
        let done = match done {
            Ok(()) => {
                let asking = principal.device().map(|d| d.id);
                let stop = self.present(ctx, party, asking).await;
                stop.map(|stop| KeepStopResponse { stop })
            }
            Err(fault) => Err(fault),
        };
        self.finish(ctx, &once, KEEP, done).await
    }

    /// Ends a running lift. It never ends a stop.
    pub(crate) async fn keep(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let id = row(party.to_bytes());
        self.boundaries
            .step_boundary(Boundary::new("trust.lift", "keep 1", Moment::BeforeChange));
        let saved = ctx
            .transaction_boxed(Cause::operation(KEEP), |tx| {
                Box::pin(async move {
                    hold(tx, id).await?;
                    match stop(tx.optional::<StopRow>((id,)).await?)? {
                        Some(found) if found.state == TrustStopState::Lifting => {
                            tx.run::<Keep>((id,)).await?;
                            Ok(Saved::Kept)
                        }
                        Some(found) if found.state == TrustStopState::Active => Ok(Saved::Present),
                        _ => Err(Fault::from(TrustError::NoStop)),
                    }
                })
            })
            .await?;
        if saved == Saved::Kept {
            let which = Which::Party(id);
            self.run_steps(ctx, which, self.timing.step).await?;
        }
        Ok(())
    }

    async fn undo(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        party: PartyId,
        once: &Once,
    ) -> Result<(), Fault> {
        self.level_permits_lift().await?;
        let found = liftable(self.protection(ctx, party).await?)?;
        let device = principal.device().map(|d| d.id);
        let own = device.map(|d| row(d.to_bytes()));
        if !found.undo_open || own.is_none() || found.device != own {
            return Err(TrustError::UndoOver.into());
        }
        let (session, person, approved) = confirmed(principal)?;
        // A thief with the unlocked phone must not take the stop back (ADR W-0022).
        if approved.strength() != Strength::ApprovePlus {
            return Err(Fault::General(GeneralError::ApprovalRequired));
        }
        self.phone_stands(person, device, found.stopped_at).await?;
        let lift = Begin {
            party,
            way: TrustLiftWay::Undo,
            wait: Duration::ZERO,
            seen: Some(found.no),
            person: Some(person),
            device,
            approval: Some((
                approved.id(),
                approved.strength(),
                approved.content().as_str().to_owned(),
                session,
            )),
            face: None,
            staff: None,
        };
        self.gives(content(&lift, &found, Approval::ApprovePlus)?)
            .await?;
        self.start(ctx, (KEEP, once), lift).await
    }

    async fn start(
        &self,
        ctx: &mut Context,
        (operation, once): (&'static str, &Once),
        lift: Begin,
    ) -> Result<(), Fault> {
        let party = row(lift.party.to_bytes());
        self.boundaries
            .step_boundary(Boundary::new("trust.lift", "start 1", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            let lift = &lift;
            Box::pin(async move {
                begin(tx, lift).await?;
                once.begins_lift(tx).await
            })
        })
        .await?;
        self.run_lift(ctx, party).await
    }

    pub(crate) async fn lift_stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::LiftEmergencyStop>,
        request: LiftEmergencyStopRequest,
    ) -> Result<LiftEmergencyStopResponse, Fault> {
        let principal = admitted.principal();
        let (party, by) = self.whose(principal, request.party_id).await?;
        // The table of §4.3 names no lift by a guardian.
        if by == TrustStopBy::Guardian {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        if let Some(first) = self.claim(ctx, &once, LIFT).await? {
            return Ok(first);
        }
        let done = if once.has_begun_lift(ctx).await? {
            self.run_lift(ctx, row(party.to_bytes())).await
        } else {
            self.lift_checked(ctx, (principal, &once), party, &request)
                .await
        };
        let done = match done {
            Ok(()) => {
                let asking = principal.device().map(|d| d.id);
                let stop = self.present(ctx, party, asking).await;
                stop.map(|stop| LiftEmergencyStopResponse { stop })
            }
            Err(fault) => Err(fault),
        };
        self.finish(ctx, &once, LIFT, done).await
    }

    async fn lift_checked(
        &self,
        ctx: &mut Context,
        (principal, once): (&Principal, &Once),
        party: PartyId,
        request: &LiftEmergencyStopRequest,
    ) -> Result<(), Fault> {
        self.level_permits_lift().await?;
        let lift = match principal.evidence() {
            Evidence::Staff(signed) => {
                let second = signed
                    .second()
                    .filter(|second| *second != signed.staff())
                    .ok_or(Fault::General(GeneralError::ApprovalRequired))?;
                Begin {
                    party,
                    way: TrustLiftWay::Branch,
                    wait: Duration::ZERO,
                    seen: None,
                    person: None,
                    device: None,
                    approval: None,
                    face: None,
                    staff: Some((signed.staff(), second)),
                }
            }
            _ => self.own_lift(ctx, principal, party, request).await?,
        };
        self.start(ctx, (LIFT, once), lift).await
    }

    async fn own_lift(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        party: PartyId,
        request: &LiftEmergencyStopRequest,
    ) -> Result<Begin, Fault> {
        let (session, person, approved) = confirmed(principal)?;
        if approved.strength() != Strength::ApprovePlus {
            return Err(Fault::General(GeneralError::ApprovalRequired));
        }
        let found = liftable(self.protection(ctx, party).await?)?;
        let device = principal.device().map(|d| d.id);
        self.phone_stands(person, device, found.stopped_at).await?;
        let face = request
            .face_check_id
            .as_ref()
            .map(|f| f.as_str().to_owned());
        let (way, wait) = if let Some(check) = &face {
            match self.ask(self.ports.face_checked(person, check)).await {
                Some(true) => (TrustLiftWay::OwnPhoneFace, Duration::ZERO),
                Some(false) => return Err(Fault::General(GeneralError::ApprovalRequired)),
                None => return Err(Fault::unanswered()),
            }
        } else {
            let settings = self.settings().await.ok_or_else(Fault::unanswered)?;
            (TrustLiftWay::OwnPhone, settings.lift_wait)
        };
        let lift = Begin {
            party,
            way,
            wait,
            seen: Some(found.no),
            person: Some(person),
            device,
            approval: Some((
                approved.id(),
                approved.strength(),
                approved.content().as_str().to_owned(),
                session,
            )),
            face,
            staff: None,
        };
        self.gives(content(&lift, &found, Approval::ApprovePlus)?)
            .await?;
        Ok(lift)
    }
}

fn content(lift: &Begin, stop: &Stop, word: Approval) -> Result<LiftContent, Fault> {
    let (Some(approval), Some(person), Some(at)) = (&lift.approval, lift.person, stop.stopped_at)
    else {
        return Err(Fault::Damaged("lift"));
    };
    Ok(LiftContent {
        approval: approval.0,
        content: approval.2.clone(),
        person,
        party: lift.party,
        stop_no: u64::try_from(stop.no).map_err(|_| Fault::Damaged("stop"))?,
        stopped_at: at.0,
        approval_word: word,
    })
}
