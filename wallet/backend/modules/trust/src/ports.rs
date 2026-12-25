// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module asks of the rest of the institution. Nothing here answers yes by itself: a
//! part that is not joined answers nothing, and nothing is never read as a yes.

use core::future::{Future, ready};
use core::time::Duration;

use kit_contract::{Approval, Base64, EntityRef, Principal, Strength};
use kit_ids::{ApprovalId, DeviceId, Instant, PartyId, SessionId, StaffId, StopOrderId};

use crate::{TrustLiftWay, TrustPointCode, TrustStep, TrustStopBy, TrustStopReason};

/// The released settings of the module (trust.md §9) that the emergency stop reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `trust.undoTime`.
    pub undo_time: Duration,
    /// `trust.liftWait`.
    pub lift_wait: Duration,
    /// `trust.stopCancelAge`.
    pub stop_cancel_age: Duration,
    /// `trust.stopCodeTries`.
    pub stop_code_tries: u32,
    /// `trust.stopsPerNetwork`.
    pub stops_per_network: u32,
}

impl Default for Settings {
    /// The defaults of the document.
    fn default() -> Self {
        Self {
            undo_time: Duration::from_mins(5),
            lift_wait: Duration::from_hours(4),
            stop_cancel_age: Duration::from_hours(24),
            stop_code_tries: 5,
            stops_per_network: 5,
        }
    }
}

/// The service level of the cell (recovery.md §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceLevel {
    /// Everything works.
    Normal,
    /// Reduced caps.
    Tightened,
    /// Only what keeps money where it is.
    Safe,
    /// Reading and stopping.
    ReadOnly,
    /// Stopping only.
    Closed,
}

/// What a step of a stop needs to be carried out. Sending it again changes nothing more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOrder {
    /// The step; never `message`, which is the event.
    pub step: TrustStep,
    /// Whose stop.
    pub party: PartyId,
    /// The number of this stop of the party.
    pub stop_no: u64,
    /// When the stop began.
    pub stopped_at: Instant,
    /// Who set it.
    pub by: TrustStopBy,
    /// Why.
    pub reason: TrustStopReason,
    /// For `sessions`: the session that stays, the one that set the stop.
    pub keep_session: Option<SessionId>,
    /// For `waiting`: movements started from here on that have not left are cancelled.
    pub cancel_since: Instant,
}

/// The order of the watch for a stop. The app checks its signature; this module does not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SignedOrder {
    /// The order.
    pub id: StopOrderId,
    /// Its signed bytes.
    pub bytes: Base64,
}

/// The answer to a step that was carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepDone {
    /// Done.
    Done,
    /// There was nothing to do; never an answer for `payments` or `exits`.
    NotNeeded,
    /// The order of the watch: the only answer that completes `exits`.
    Ordered(SignedOrder),
}

/// Who checks a lift for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enforcer {
    /// `risk`, which holds `payments`.
    Risk,
    /// The watch, which holds `exits`.
    Watch,
}

/// The evidence of a lift as the request layer checked it, handed on unchanged. This module
/// does not call it good for those who receive it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiftProof {
    /// Whose stop.
    pub party: PartyId,
    /// The number of the stop.
    pub stop_no: u64,
    /// The way of §4.3.
    pub way: TrustLiftWay,
    /// The order of the watch for the stop, where it has come.
    pub stop_order: Option<StopOrderId>,
    /// The person who confirmed.
    pub person: Option<PartyId>,
    /// The phone of that person.
    pub device: Option<DeviceId>,
    /// The session of that person.
    pub session: Option<SessionId>,
    /// The confirmation, which `identity` holds.
    pub approval: Option<ApprovalId>,
    /// How strong it is.
    pub strength: Option<Strength>,
    /// Hash of the content that the person saw.
    pub content: Option<String>,
    /// The face check of `identity`.
    pub face_check: Option<String>,
    /// The two members of staff who signed.
    pub staff: Option<(StaffId, StaffId)>,
}

/// The question whether a confirmation was given over exactly this lift.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiftContent {
    /// The confirmation.
    pub approval: ApprovalId,
    /// Hash of the content that the person saw.
    pub content: String,
    /// Who confirmed.
    pub person: PartyId,
    /// Whose stop.
    pub party: PartyId,
    /// The number of the stop.
    pub stop_no: u64,
    /// When it began.
    pub stopped_at: Instant,
    /// `approve` for an undo, else `approve+`.
    pub approval_word: Approval,
}

/// What `identity` and the guard know of a phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhoneStanding {
    /// When it was registered.
    pub registered_at: Instant,
    /// Whether it is in its cooling-off.
    pub cooling_off: bool,
    /// Whether it is in the quiet period of the guard.
    pub quiet: bool,
}

/// What the module that owns a point of the overview says about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attention {
    /// Whether the point needs attention.
    pub needed: bool,
    /// Since when.
    pub since: Option<Instant>,
    /// What it is about.
    pub reference: Option<EntityRef>,
}

/// Every question and order to another part. An absent answer is never a yes.
pub trait Ports: Send + Sync + 'static {
    /// The released settings.
    fn settings(&self) -> impl Future<Output = Option<Settings>> + Send {
        ready(None)
    }
    /// The service level of the cell, from the stop orders.
    fn service_level(&self) -> impl Future<Output = Option<ServiceLevel>> + Send {
        ready(None)
    }
    /// The party whose own phone signed this request without a session, or whose number the
    /// operator confirmed on USSD.
    fn signed_by(&self, _: &Principal) -> impl Future<Output = Option<PartyId>> + Send {
        ready(None)
    }
    /// The network address or outlet from which an unsigned request came.
    fn source_of(&self, _: &Principal) -> impl Future<Output = Option<String>> + Send {
        ready(None)
    }
    /// The party of a phone number. The number is personal data.
    fn party_of_number(&self, _: &str) -> impl Future<Output = Option<PartyId>> + Send {
        ready(None)
    }
    /// The party whose number, date of birth and end of the identity document are these.
    fn party_of_identity(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> impl Future<Output = Option<PartyId>> + Send {
        ready(None)
    }
    /// The standing of a phone of a person.
    fn phone_standing(
        &self,
        _: PartyId,
        _: DeviceId,
    ) -> impl Future<Output = Option<PhoneStanding>> + Send {
        ready(None)
    }
    /// Whether this face check of `identity` passed for the person.
    fn face_checked(&self, _: PartyId, _: &str) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// Whether the confirmation was given over exactly this lift.
    fn confirms_lift(&self, _: &LiftContent) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// Carries out a step of a stop with its owner.
    fn carry_out(&self, _: &StepOrder) -> impl Future<Output = Option<StepDone>> + Send {
        ready(None)
    }
    /// Hands a lift to a part that enforces the stop: true when it has lifted, false when it
    /// refuses the evidence.
    fn lift(&self, _: Enforcer, _: &LiftProof) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// Tells `risk` that one source asked for more stops than allowed.
    fn report_flood(&self, _: &str) -> impl Future<Output = ()> + Send {
        ready(())
    }
    /// What the owner of a point of the overview says.
    fn attention(
        &self,
        _: PartyId,
        _: Option<DeviceId>,
        _: TrustPointCode,
    ) -> impl Future<Output = Option<Attention>> + Send {
        ready(None)
    }
}

/// No part is joined.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unjoined;

impl Ports for Unjoined {}
