// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What disputes need from other parts. Every answer that is missing is unknown: it is never
//! a yes, never paid and never refused.

use core::future::{Future, ready};
use core::time::Duration;

use kit_contract::{Code, UuidText};
use kit_ids::{DisputeId, Instant, MovementId, PartyId, StaffId};
use kit_money::Money;

/// The released settings of disputes (support.md §9 and §15).
#[derive(Clone, Debug, Default)]
pub struct DisputeSettings {
    /// One rule for each kind that may be opened; a kind without one is not opened.
    pub rules: Vec<KindRule>,
    /// `support.fourEyesAmount`; nothing: every decision needs two persons.
    pub four_eyes_amount: Option<Money>,
    /// `support.executionTime` in business days.
    pub execution_days: u32,
    /// `support.provisionalTime` in business days.
    pub provisional_days: u32,
    /// `support.appealWindow`.
    pub appeal_window: Duration,
    /// `liability.creditDays` of the place in business days, where it sets a period.
    pub credit_days: Option<u32>,
    /// `liability.creditMax`.
    pub credit_max: Option<Money>,
    /// The kinds that the country pack counts as errors of the institution for
    /// `liability.creditDays`, besides `failed_but_charged`.
    pub institution_errors: Vec<Code>,
    /// `liability.customerMax`: the most the customer bears when the report came within the
    /// time after the payment.
    pub customer_max: Vec<(Duration, Money)>,
    /// `tricked.*`: what the place gives back to a deceived customer.
    pub tricked: TrickedRule,
}

/// What the law of the place says about a payment made because of a deception. Its default,
/// for a place that says nothing: staff decide, no refund follows by itself.
#[derive(Clone, Debug, Default)]
pub struct TrickedRule {
    /// `tricked.refund`.
    pub refund: bool,
    /// `tricked.reportDays`; nothing: every report is in time.
    pub report_days: Option<u32>,
    /// `tricked.refundHours`.
    pub refund_hours: Option<u32>,
    /// `tricked.refundMax`; nothing: no limit.
    pub refund_max: Option<Money>,
    /// `tricked.excessMax`; nothing: the customer bears no part.
    pub excess_max: Option<Money>,
    /// `tricked.receiverShare` in percent; without one nothing is claimed from others.
    pub receiver_share: u8,
    /// `tricked.refusalReasons`.
    pub refusal_reasons: Vec<Code>,
}

/// The dates and limits of one kind.
#[derive(Clone, Debug)]
pub struct KindRule {
    /// The kind of §15.
    pub kind: Code,
    /// `support.disputeWindow` in days from the movement.
    pub window_days: u32,
    /// `support.disputeTime`.
    pub longest_days: u32,
    /// Business days; else calendar days.
    pub business_days: bool,
    /// `support.otherSideTime`; nothing: no other side is heard.
    pub other_side: Option<Duration>,
    /// `support.provisionalCredit`: the most that is credited before the decision.
    pub provisional_max: Option<Money>,
}

/// A movement of the person who asks, as `movement` knows it.
#[derive(Clone, Debug)]
pub struct DisputedMovement {
    /// How much was moved.
    pub amount: Money,
    /// When.
    pub created_at: Instant,
    /// The dispute kinds that fit its type.
    pub kinds: Vec<Code>,
    /// The other party, where there is one.
    pub other_party: Option<PartyId>,
    /// The outcome is still unknown.
    pub pending: bool,
    /// Cash was handed over at an agent.
    pub at_agent: bool,
    /// When the person reported the loss of the phone or card, if before now.
    pub reported_at: Option<Instant>,
    /// The money went to another institution.
    pub outside: bool,
}

/// A payment from another institution that arrived here.
#[derive(Clone, Debug)]
pub struct ArrivedMovement {
    /// Who received it.
    pub party: PartyId,
    /// How much arrived.
    pub amount: Money,
    /// The institution that sent it.
    pub sender: Code,
}

/// An amount about one deception for the owner of the money. Dispute, movement and revision
/// are its key; of a claim the highest revision holds, and its amount is the whole claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShareClaim {
    /// The case.
    pub dispute: DisputeId,
    /// The payment; for a return that is set against the refund, the first one of the case.
    pub movement: MovementId,
    /// The customer.
    pub party: PartyId,
    /// Counts from 1.
    pub revision: u32,
    /// How much.
    pub amount: Money,
}

/// What another institution is paid for its claim, once for each claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimPayment {
    /// The claim; also the key of the payment.
    pub claim: UuidText,
    /// Who is paid.
    pub claimant: Code,
    /// Its own number of the case.
    pub reference: String,
    /// The payment that had arrived.
    pub movement: MovementId,
    /// How much.
    pub amount: Money,
}

/// A movement that an event names, with whose it is.
#[derive(Clone, Debug)]
pub struct SystemMovement {
    /// Whose money.
    pub party: PartyId,
    /// The movement.
    pub movement: DisputedMovement,
    /// The money left the customer, and nothing was completed, delivered or released.
    pub unpaid: bool,
}

/// One piece of evidence, held where it came from; only its reference is kept here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    /// What it is, as `approval` or `float_entry`.
    pub kind: Code,
    /// The part that holds it.
    pub source: Code,
    /// When it happened.
    pub at: Instant,
    /// Where it is.
    pub reference: String,
}

/// A protective step of §15 that the module has carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protection {
    /// `report_to_trust`, `ask_hold`, `watch_outlet`, `keep_asking` or `freeze_card`.
    pub step: Code,
    /// The dispute; also the key under which a repeat does nothing again.
    pub dispute: DisputeId,
    /// Who is protected.
    pub party: PartyId,
    /// The movement.
    pub movement: MovementId,
}

/// What the other side is asked: what it already holds, and nothing of the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherSideQuestion {
    /// The dispute.
    pub dispute: DisputeId,
    /// Who is asked.
    pub party: PartyId,
    /// The movement, its reference.
    pub movement: MovementId,
    /// Its amount.
    pub amount: Money,
    /// Its time.
    pub at: Instant,
    /// The question: the kind of the dispute.
    pub kind: Code,
    /// Until when.
    pub due_at: Instant,
}

/// What a party of a dispute is told apart from the events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisputeNotice {
    /// The dispute.
    pub dispute: DisputeId,
    /// Who is told.
    pub party: PartyId,
    /// `credit_taken_back`, `payment_delayed`, `number_and_date` or `new_date`.
    pub code: Code,
    /// The number of the dispute.
    pub number: String,
    /// The date that holds.
    pub due_at: Instant,
    /// The body to which the customer may go.
    pub authority: Option<String>,
}

/// What the owner of the money is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Act {
    /// `movement.Reverse`.
    Reversal,
    /// A refund of the merchant module.
    Refund,
    /// The recall of a transfer.
    Return,
    /// A chargeback of `cards`.
    Chargeback,
    /// An adjustment of `operations`.
    Adjustment,
    /// The provisional credit: an `adjustment` with a second person.
    ProvisionalCredit,
    /// A `dispute_credit` movement by rule.
    DisputeCredit,
    /// `movement.Reverse` of the provisional credit.
    TakeBackProvisional,
    /// `movement.Reverse` of the credit by rule.
    TakeBackCredit,
    /// A second movement by rule that takes back what an appeal no longer grants; the first
    /// is never changed.
    TakeBackResult,
}

impl Act {
    const ALL: [(Self, &str); 10] = [
        (Self::Reversal, "reversal"),
        (Self::Refund, "refund"),
        (Self::Return, "return"),
        (Self::Chargeback, "chargeback"),
        (Self::Adjustment, "adjustment"),
        (Self::ProvisionalCredit, "provisional_credit"),
        (Self::DisputeCredit, "dispute_credit"),
        (Self::TakeBackProvisional, "take_back_provisional"),
        (Self::TakeBackCredit, "take_back_credit"),
        (Self::TakeBackResult, "take_back_result"),
    ];

    /// The word of the act.
    #[must_use]
    pub fn code(self) -> &'static str {
        Self::ALL.iter().find(|a| a.0 == self).map_or("", |a| a.1)
    }

    pub(crate) fn of(code: &str) -> Option<Self> {
        Self::ALL.iter().find(|a| a.1 == code).map(|a| a.0)
    }
}

/// One act that the owner of the money is asked for. Dispute, act and round are its key: the
/// same key is never paid twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remedy {
    /// The dispute.
    pub dispute: DisputeId,
    /// What is asked.
    pub act: Act,
    /// The number of the decision; 0 for a credit and its taking back.
    pub round: u32,
    /// The disputed movement; the credit movement for a taking back, and the last movement of
    /// the result where an appeal takes it back.
    pub movement: MovementId,
    /// Whose money.
    pub party: PartyId,
    /// How much.
    pub amount: Money,
    /// Who of the staff asked first, where one did; somebody else approves.
    pub asked_by: Option<StaffId>,
}

/// What the owner of the money says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemedyAnswer {
    /// Not yet done: neither paid nor refused.
    Waiting,
    /// Refused; nothing was booked.
    Refused,
    /// The owner has made a movement for it.
    Done {
        /// The movement.
        movement: MovementId,
        /// It is completed or linked; else its event is awaited.
        completed: bool,
        /// The second person of the owner, where one approved.
        approved_by: Option<StaffId>,
    },
}

/// What a dispute needs from other parts.
pub trait DisputePorts: Send + Sync + 'static {
    /// The movement of `movement` if it is one of `owner`; `Some(None)` if it is not.
    fn disputed_movement(
        &self,
        _owner: &str,
        _movement: MovementId,
    ) -> impl Future<Output = Option<Option<DisputedMovement>>> + Send {
        ready(None)
    }

    /// The movement that an event names; `Some(None)` if there is none.
    fn event_movement(
        &self,
        _movement: MovementId,
    ) -> impl Future<Output = Option<Option<SystemMovement>>> + Send {
        ready(None)
    }

    /// The evidence of §15 for a dispute of `kind` about the movement.
    fn evidence(
        &self,
        _kind: &Code,
        _movement: MovementId,
    ) -> impl Future<Output = Option<Vec<Evidence>>> + Send {
        ready(None)
    }

    /// Whether the person has a mark in force that more care is needed (`party.GetCare`,
    /// purpose `more_care`).
    fn needs_care(&self, _party: PartyId) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }

    /// Carries out a protective step.
    fn protect(&self, _step: Protection) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }

    /// Asks the other side.
    fn ask_other_side(
        &self,
        _question: OtherSideQuestion,
    ) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }

    /// Tells a party.
    fn tell_party(&self, _notice: DisputeNotice) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }

    /// Asks the owner of the money, or asks again what became of it.
    fn carry_out(&self, _remedy: Remedy) -> impl Future<Output = Option<RemedyAnswer>> + Send {
        ready(None)
    }

    /// Lets the claim against the institution of the receiver stand in `settlement`.
    fn claim_share(&self, _claim: ShareClaim) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }

    /// Takes what came back above the loss for the institution, which has paid the refund.
    fn set_against(&self, _claim: ShareClaim) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }

    /// The payment of another institution that arrived here; `Some(None)` if there is none.
    fn arrived_movement(
        &self,
        _movement: MovementId,
    ) -> impl Future<Output = Option<Option<ArrivedMovement>>> + Send {
        ready(None)
    }

    /// Pays another institution, or answers what became of it.
    fn pay_claim(
        &self,
        _payment: ClaimPayment,
    ) -> impl Future<Output = Option<RemedyAnswer>> + Send {
        ready(None)
    }
}
