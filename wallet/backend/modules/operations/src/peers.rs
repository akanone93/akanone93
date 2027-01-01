// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module asks of others. Other modules are reached only through this trait, and
//! each call hands on the pass of the person (`OPS-001`).

use core::future::Future;

use kit_contract::shared::queue::QueueKind;
use kit_contract::{Base64, Code, PersonalText, Principal, Refused};
use kit_ids::{Instant, PartyId, StaffChangeId, StaffId};

use crate::books::Books;
use crate::daily::Daily;
use crate::files::Files;
use crate::help::Help;
use crate::ports::{Alarms, Watch};
use crate::system::System;
use crate::{OpsEntry, OpsMatch, OpsSearchKind, OpsSection};

/// Another part did not answer. Nothing is assumed about what it would have said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Down;

/// Why an owner module did not give what was asked of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerFault {
    /// It did not answer. Nothing is known.
    Down,
    /// It refused: the person lacks its right, or its own rules forbid it.
    Denied,
}

/// What came of a call to the module that owns an action.
#[derive(Debug)]
pub enum ActFault {
    /// No answer: it may or may not have been carried out.
    Lost,
    /// Refused for certain, with its error.
    Refused(Refused),
}

/// One action for the module that owns it, which checks the pass, the right and, from
/// class `S1`, every signature of the change itself.
#[derive(Debug, Clone, Copy)]
pub struct ActionCall<'a> {
    /// The row of section 17, such as `identity.BlockAccess`.
    pub action: &'static str,
    /// Its class, 0 to 4.
    pub class: i16,
    /// The entity acted on.
    pub subject: &'a str,
    /// The customer of the view or item; the owner refuses a subject of another one.
    pub party: Option<PartyId>,
    /// The signed change, from class `S1`.
    pub change: Option<&'a str>,
    /// The content, where no change holds it.
    pub content: Option<&'a Base64>,
    /// The idempotency key, the same for every repeat.
    pub key: &'a str,
    /// The reason.
    pub reason: &'a str,
}

/// One decision for the owner of a queue.
#[derive(Debug, Clone, Copy)]
pub struct DecisionCall<'a> {
    /// The queue.
    pub kind: &'a str,
    /// What is decided.
    pub subject: &'a str,
    /// The decision.
    pub decision: &'a str,
    /// The signed change, where two persons decide.
    pub change: Option<&'a str>,
    /// The same for every repeat of this decision.
    pub key: &'a str,
    /// The reason.
    pub reason: &'a str,
}

/// One sensitive action that `risk` decides as `staff_action` before it runs (`RSK-100`).
#[derive(Debug, Clone, Copy)]
pub struct StaffAct<'a> {
    /// The action, or `ops.DecideItem`, `ops.ApproveBulk`.
    pub action: &'a str,
    /// What it acts on.
    pub subject: &'a str,
    /// The same for every repeat of this action.
    pub key: &'a str,
}

/// What `risk` decided about an act of a member of staff. Only `Allow` lets it run: this
/// module cannot ask for the further confirmation of a challenge, so it counts as refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaffOutcome {
    /// It may run.
    Allow,
    /// A new confirmation and a reason are asked for.
    Challenge,
    /// It waits.
    Hold,
    /// It may not run.
    Refuse,
}

/// `ops.customerViewVisibility`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Every view is listed to the customer.
    All,
    /// Views in which something was done.
    ActionsOnly,
    /// None.
    None,
}

/// One exact value to find records by. `Debug` never shows the value.
#[derive(Clone, Copy)]
pub struct Criterion<'a> {
    /// What kind of value it is.
    pub kind: OpsSearchKind,
    /// The value, checked for its exact form.
    pub value: &'a str,
    /// Part of a name; only with the last four digits of a card.
    pub name_part: Option<&'a str>,
    /// The most entries that may be returned.
    pub limit: u32,
}

impl core::fmt::Debug for Criterion<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Criterion")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// A head of the audit chain as the watch holds it, outside this cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Root {
    /// The number of the last entry of the minute.
    pub seq: u64,
    /// The minute.
    pub minute: Instant,
    /// The hash of that entry.
    pub hash: [u8; 32],
}

/// The other parts of the system, and the settings.
pub trait Peers: Files + Daily + System + Help + Books + Watch + Alarms + Send + Sync {
    /// Whether the settings are known to be those in force. While they are not, only what stops
    /// is carried out (`CFG-012`, `OPS-036`).
    fn settings_in_force(&self) -> bool;

    /// Records that have exactly this value, masked by the module that owns them.
    fn find(
        &self,
        pass: &Principal,
        criterion: Criterion<'_>,
    ) -> impl Future<Output = Result<Vec<OpsMatch>, Down>> + Send;

    /// Those of the parties that risk marks as of public interest, or the institution
    /// marks as protected.
    fn protected(
        &self,
        pass: &Principal,
        parties: &[PartyId],
    ) -> impl Future<Output = Result<Vec<PartyId>, Down>> + Send;

    /// The branch or team of a member of staff; `None` if it is not known.
    fn unit_of(
        &self,
        pass: &Principal,
        person: StaffId,
    ) -> impl Future<Output = Result<Option<Code>, Down>> + Send;

    /// The queues whose kind and skills match the person and that the person may decide
    /// (`OPS-045`).
    fn queues_of(
        &self,
        pass: &Principal,
    ) -> impl Future<Output = Result<Vec<QueueKind>, Down>> + Send;

    /// The role under which a member of staff works: of several the first one of `wanted` that
    /// the person holds, and else any. `None` if it is not known.
    fn role_of(
        &self,
        pass: &Principal,
        person: StaffId,
        wanted: &[&str],
    ) -> impl Future<Output = Result<Option<Code>, Down>> + Send;

    /// A keyed hash of the content of a request, with a key that stands in no database.
    /// Equal content gives the equal mark; the mark does not reveal the content.
    fn content_mark(&self, content: &[u8]) -> [u8; 32];

    /// The roots of the minutes from the one of `from` up to the first that covers `to`.
    fn witnessed(
        &self,
        pass: &Principal,
        from: u64,
        to: u64,
    ) -> impl Future<Output = Result<Vec<Root>, Down>> + Send;

    /// A section of the record, masked by the module that owns it, which checks the pass
    /// and its own right (`OPS-014`).
    fn section(
        &self,
        pass: &Principal,
        party: PartyId,
        section: OpsSection,
    ) -> impl Future<Output = Result<Vec<OpsEntry>, PeerFault>> + Send;

    /// One full value through `party.Get`, under its limits (`OPS-016`).
    fn reveal(
        &self,
        pass: &Principal,
        party: PartyId,
        field: &Code,
    ) -> impl Future<Output = Result<PersonalText, PeerFault>> + Send;

    /// `ops.customerViewLifetime`, in seconds.
    fn view_lifetime_seconds(&self) -> u32;

    /// `ops.customerViewVisibility`.
    fn view_visibility(&self) -> Visibility;

    /// The most full values that one person may ask for in an hour.
    fn reveal_hourly_max(&self) -> u32;

    /// A mark of the present state of the subject, to notice a change (`OPS-032`).
    fn state_of(
        &self,
        pass: &Principal,
        action: &'static str,
        subject: &str,
    ) -> impl Future<Output = Result<[u8; 32], Down>> + Send;

    /// Opens a change with `staff.PrepareChange`; the same key gives the same change.
    fn prepare_change(
        &self,
        pass: &Principal,
        call: ActionCall<'_>,
    ) -> impl Future<Output = Result<StaffChangeId, PeerFault>> + Send;

    /// Lets a change end.
    fn end_change(
        &self,
        pass: &Principal,
        change: &str,
    ) -> impl Future<Output = Result<(), Down>> + Send;

    /// Carries out an action in the module that owns it (`OPS-031`).
    fn act(
        &self,
        pass: &Principal,
        call: ActionCall<'_>,
    ) -> impl Future<Output = Result<(), ActFault>> + Send;

    /// The queues whose kind and skills match another member of staff, who is to be
    /// handed an item.
    fn queues_for(
        &self,
        pass: &Principal,
        person: StaffId,
    ) -> impl Future<Output = Result<Vec<QueueKind>, Down>> + Send;

    /// `risk.Decide` of the kind `staff_action` for the member of staff of the principal.
    /// A host that supplies none refuses every sensitive action.
    fn staff_decision(
        &self,
        principal: &Principal,
        act: StaffAct<'_>,
    ) -> impl Future<Output = Result<StaffOutcome, Down>> + Send {
        let _ = (principal, act);
        async { Err(Down) }
    }

    /// Whether this decision of a queue needs a second person.
    fn needs_second(&self, kind: &str, decision: &Code) -> bool;

    /// Carries out a decision in the module that owns the queue, which checks the pass and
    /// the signed change itself.
    fn decide(
        &self,
        pass: &Principal,
        call: DecisionCall<'_>,
    ) -> impl Future<Output = Result<(), ActFault>> + Send;

    /// `ops.escalateBefore`, in seconds.
    fn escalate_before_seconds(&self) -> u32;

    /// `ops.queueDeadlines`, in seconds from now, for an item that names none.
    fn queue_deadline_seconds(&self, kind: QueueKind) -> u32;

    /// `ops.claimIdleTimeout`, in seconds.
    fn claim_idle_seconds(&self) -> u32;

    /// `ops.deadlineAmber`, in percent.
    fn deadline_amber_percent(&self) -> u32;

    /// `ops.searchMaxResults`.
    fn search_max_results(&self) -> u32;

    /// `ops.searchDailyMax`.
    fn search_daily_max(&self) -> u32;

    /// Tells the compliance officer that a member of staff reached a limit or a record
    /// that is closed to them.
    fn alert(&self, person: StaffId, code: &'static str) -> impl Future<Output = ()> + Send;
}
