// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module asks of the rest of the institution. Nothing here answers yes by itself: a
//! part that is not joined answers nothing, and nothing is never read as a yes.

use core::future::{Future, ready};
use core::time::Duration;

use kit_contract::{Approval, Base64, EntityRef, Language, Principal, Strength, Token};
use kit_ids::{
    ApprovalId, DeviceId, Instant, MovementId, PartyId, QuoteId, SessionId, StaffId, StopOrderId,
};
use kit_money::{Currency, Money};

use crate::report_ports::ReportPorts;
use crate::{
    TrustAlso, TrustFirstPayment, TrustLiftWay, TrustPointCode, TrustStep, TrustStopBy,
    TrustStopReason, TrustWarningAnswer, TrustWarningCode,
};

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
    /// `trust.trustedAnswerTime`, at most 72 h.
    pub trusted_answer_time: Duration,
    /// `trust.hintMaxAge`.
    pub hint_max_age: Duration,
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
            trusted_answer_time: Duration::from_hours(24),
            hint_max_age: Duration::from_secs(60),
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
    /// When this sending began. A stop that is kept during its lift is sent again under the
    /// same number: whoever answers from memory by a key must tell the two apart.
    pub sent_at: Instant,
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

/// The released settings of the protections and trusted persons (trust.md §9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protective {
    /// `trust.loosenWait`.
    pub loosen_wait: Duration,
    /// `trust.trustedMinLevel`.
    pub trusted_min_level: u8,
    /// `trust.trustedFor`.
    pub trusted_for: u8,
    /// The currency of the institution.
    pub currency: Currency,
}

/// What the register of parties says about somebody who is to be a trusted person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartyStanding {
    /// A person, not a company or another organisation.
    pub person: bool,
    /// The verified level.
    pub level: u8,
    /// Not of age.
    pub minor: bool,
    /// Restricted, closed or reported dead.
    pub restricted: bool,
}

/// The question whether a confirmation was given over exactly this change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeContent {
    /// The confirmation.
    pub approval: ApprovalId,
    /// Hash of the content that the person saw.
    pub content: String,
    /// Who confirmed.
    pub person: PartyId,
    /// The operation.
    pub operation: &'static str,
    /// The request as written.
    pub request: String,
}

/// The evidence of a looser choice, handed on unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeProof {
    /// The confirmation.
    pub approval: ApprovalId,
    /// Hash of the content that the person saw.
    pub content: String,
    /// The request that was confirmed.
    pub request: String,
    /// The phone.
    pub device: Option<DeviceId>,
    /// The session.
    pub session: SessionId,
}

/// The protection of a person as `risk` is to hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtectionOrder {
    /// Rises with every change of the person; the same number is the same protection.
    pub version: u64,
    /// The person.
    pub party: PartyId,
    /// One trusted person in whose scope payments wait.
    pub trusted: Option<PartyId>,
    /// The lowest amount of all scopes.
    pub above: Option<Money>,
    /// All kinds of all scopes.
    pub also: Vec<TrustAlso>,
    /// The choice for first payments.
    pub first_payment: TrustFirstPayment,
    /// For `wait`.
    pub wait: Option<Duration>,
    /// The latest confirmations of looser choices.
    pub proofs: Vec<ChangeProof>,
}

/// The released settings of notices about frauds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoticeLimits {
    /// `trust.noticeMax`.
    pub most: u8,
    /// `trust.noticeLife`.
    pub life: Duration,
}

/// What `movement` knows of a quote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteFacts {
    /// Who pays.
    pub party: PartyId,
    /// The codes of the warnings that the decision of `risk` named.
    pub warnings: Vec<String>,
    /// When the quote ends.
    pub until: Instant,
}

/// An answer to a warning as `risk` is to take it. The proof is handed on unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarningRecord {
    /// Who answered.
    pub party: PartyId,
    /// The quote.
    pub quote: QuoteId,
    /// The warning.
    pub warning: TrustWarningCode,
    /// The answer.
    pub answer: TrustWarningAnswer,
    /// The pass of the request of the phone.
    pub pass: Option<Token>,
    /// The USSD session of the person, instead of a pass.
    pub session: Option<SessionId>,
}

/// Every question and order to another part. An absent answer is never a yes.
pub trait Ports: ReportPorts {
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
    /// The released settings of the protections.
    fn protective(&self) -> impl Future<Output = Option<Protective>> + Send {
        ready(None)
    }
    /// The waiting time for first payments that the institution sets for this customer; zero
    /// where it sets none.
    fn first_payment_floor(&self, _: PartyId) -> impl Future<Output = Option<Duration>> + Send {
        ready(None)
    }
    /// The standing of a party.
    fn party_standing(&self, _: PartyId) -> impl Future<Output = Option<PartyStanding>> + Send {
        ready(None)
    }
    /// Whether the confirmation was given over exactly this change.
    fn confirms_change(&self, _: &ChangeContent) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// Hands the protection of a person to `risk`: true when it holds it.
    fn protect(&self, _: &ProtectionOrder) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// The quote; `Some(None)` where there is none.
    fn quote(&self, _: QuoteId) -> impl Future<Output = Option<Option<QuoteFacts>>> + Send {
        ready(None)
    }
    /// The pass of this request of the phone.
    fn pass_of(&self, _: &Principal) -> impl Future<Output = Option<Token>> + Send {
        ready(None)
    }
    /// Hands an answer to `risk`: true when it took it, false when it refuses the proof.
    fn record_answer(&self, _: &WarningRecord) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// The quotes by which these payments were made, for the report of `TRS-045`.
    fn quotes_of(&self, _: &[MovementId]) -> impl Future<Output = Option<Vec<QuoteId>>> + Send {
        ready(None)
    }
    /// `trust.warningPause` of a warning.
    fn warning_pause(&self, _: TrustWarningCode) -> impl Future<Output = Option<Duration>> + Send {
        ready(None)
    }
    /// The active languages of the institution, the first one first.
    fn languages(&self) -> impl Future<Output = Option<Vec<Language>>> + Send {
        ready(None)
    }
    /// `trust.warningShare` in hundredths of a percent.
    fn warning_share(&self) -> impl Future<Output = Option<u32>> + Send {
        ready(None)
    }
    /// How many payments the institution has had today.
    fn payments_today(&self) -> impl Future<Output = Option<u64>> + Send {
        ready(None)
    }
    /// Tells staff that so many of the payments of a day carry a warning: true when told.
    fn warnings_too_common(&self, _: u64, _: u64) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// The released settings of notices.
    fn notice_limits(&self) -> impl Future<Output = Option<NoticeLimits>> + Send {
        ready(None)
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

impl ReportPorts for Unjoined {}
impl Ports for Unjoined {}
