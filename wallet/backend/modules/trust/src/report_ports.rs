// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a report of fraud asks of the rest of the institution. An absent answer is never a
//! yes: what was not answered stays to be done.

use core::future::{Future, ready};
use core::time::Duration;

use kit_contract::{Code, EntityRef, PersonalNote, UuidText};
use kit_ids::{
    ApprovalId, CaseId, DeviceId, FraudReportId, Instant, MovementId, PartyId, SessionId, StaffId,
    WalletId,
};
use kit_money::Money;

use crate::TrustReportKind;

/// The released settings of reports (trust.md §9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportSettings {
    /// `trust.reportWindow`.
    pub window: Duration,
    /// `trust.reportDeadline`.
    pub deadline: Duration,
    /// Present only while `trust.keepAtReceiver` is on.
    pub keep: Option<KeepRules>,
}

/// The released settings under which an amount is kept at a receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeepRules {
    /// `trust.keepWindow`.
    pub window: Duration,
    /// `trust.keepTime`.
    pub time: Duration,
    /// `trust.keepPerReporter`.
    pub per_reporter: u32,
}

/// What `risk` needs to keep an amount; it checks the conditions for itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeepAsk {
    /// The wallet of the receiver.
    pub wallet: WalletId,
    /// The confirmation of the person with `approve`.
    pub approval: ApprovalId,
    /// Hash of the content that the person saw.
    pub content: String,
    /// The request that was confirmed, handed on unchanged.
    pub request: String,
    /// The phone.
    pub device: Option<DeviceId>,
    /// The session.
    pub session: SessionId,
}

impl Default for ReportSettings {
    /// The defaults of the document.
    fn default() -> Self {
        Self {
            window: Duration::from_hours(400 * 24),
            deadline: Duration::from_hours(2),
            keep: None,
        }
    }
}

/// To whom a payment went, as `movement` knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Receiver {
    /// A party of this institution.
    Inside {
        /// The receiving party.
        party: PartyId,
        /// Its wallet.
        wallet: WalletId,
        /// A person, and no shop, outlet, company or institution.
        person: bool,
        /// The first payment of this payer to this receiver.
        first: bool,
    },
    /// An account at another institution; the text names it and is personal data.
    Outside(String),
}

/// What `movement` knows of a payment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaymentFacts {
    /// Who paid.
    pub payer: PartyId,
    /// How much.
    pub amount: Money,
    /// When it was made.
    pub made_at: Instant,
    /// When it was completed, where it is.
    pub completed_at: Option<Instant>,
    /// Whether the money has come back already.
    pub returned: bool,
    /// Where it went.
    pub receiver: Option<Receiver>,
}

/// What another part is asked to do for a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportAction {
    /// `risk` opens the one case `customer_report` of this report.
    Case,
    /// `risk` takes later facts into the case.
    Evidence,
    /// `risk` learns that the report was a mistake.
    WithdrawCase,
    /// `risk` joins the cases of these reports, raises them and tells the fraud desk.
    JoinCases,
    /// `support` opens the dispute of one payment.
    Dispute,
    /// The recall of one payment with the reason `fraud`.
    Recall,
    /// The institution of the receiver is told.
    InstitutionNotice,
    /// The sessions on other phones end.
    Sessions,
    /// The payer code ends.
    PayerCode,
    /// The phone is blocked.
    PhoneBlock,
    /// The receiver of this payment is blocked for further payments of the person.
    PayeeBlock,
    /// `risk` keeps what is still there of one payment, at most its amount.
    Keep,
    /// `risk` frees what it keeps of one payment, at once.
    Release,
    /// The time is over: done only where `risk` keeps nothing of the payment any more.
    KeptEnded,
}

impl ReportAction {
    /// The step of the report that this is.
    #[must_use]
    pub const fn step(self) -> &'static str {
        match self {
            Self::Case => "case",
            Self::Evidence => "evidence",
            Self::WithdrawCase => "withdraw_case",
            Self::JoinCases => "join",
            Self::Dispute => "dispute",
            Self::Recall => "recall",
            Self::InstitutionNotice => "notice",
            Self::Sessions => "sessions",
            Self::PayerCode => "payer_code",
            Self::PhoneBlock => "phone_block",
            Self::PayeeBlock => "payee_block",
            Self::Keep => "keep",
            Self::Release | Self::KeptEnded => "release",
        }
    }

    pub(crate) fn of(step: &str) -> Option<Self> {
        [
            Self::Case,
            Self::Evidence,
            Self::WithdrawCase,
            Self::JoinCases,
            Self::Dispute,
            Self::Recall,
            Self::InstitutionNotice,
            Self::Sessions,
            Self::PayerCode,
            Self::PhoneBlock,
            Self::PayeeBlock,
            Self::Keep,
            Self::Release,
        ]
        .into_iter()
        .find(|action| action.step() == step)
    }
}

/// One thing to be done for a report. A repeat carries the same key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportOrder {
    /// What.
    pub action: ReportAction,
    /// The key that makes a repeat change nothing more.
    pub key: String,
    /// The report.
    pub report: FraudReportId,
    /// Who reports.
    pub party: PartyId,
    /// The kind of report.
    pub kind: TrustReportKind,
    /// Every payment of the report.
    pub movements: Vec<MovementId>,
    /// The payment of this step, where it is about one.
    pub movement: Option<MovementId>,
    /// The receiver of that payment inside the institution.
    pub payee: Option<PartyId>,
    /// The case of the report; for a new case, the earlier one to link to.
    pub case: Option<CaseId>,
    /// Until when the case is to be decided (`trust.reportDeadline`).
    pub decide_by: Instant,
    /// The reports whose cases belong together with this one.
    pub joined: Vec<FraudReportId>,
    /// What the person wrote, for the case alone.
    pub text: Option<PersonalNote>,
    /// The amount of the payment, for keeping it.
    pub amount: Option<Money>,
    /// For keeping.
    pub keep: Option<KeepAsk>,
}

/// The answer to an order that was carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportDone {
    /// Done.
    Done,
    /// Done, and this is what was made of it.
    Referenced(EntityRef),
    /// It cannot be done, and why; never an answer for a case.
    NotPossible(Code),
    /// `risk` keeps this much until then.
    Kept {
        /// The restriction of the wallet.
        restriction: UuidText,
        /// How much, at most the payment.
        amount: Money,
        /// When it is free again by itself.
        ends_at: Instant,
    },
}

/// Every question and order of reports. Nothing here answers by itself.
pub trait ReportPorts: Send + Sync + 'static {
    /// What goes into a task of its own. Who answers by the work in hand hands it on here.
    fn beside<F>(work: F) -> impl Future<Output = F::Output> + Send + 'static
    where
        F: Future<Output: Send> + Send + 'static,
    {
        work
    }
    /// The released settings of reports.
    fn report_settings(&self) -> impl Future<Output = Option<ReportSettings>> + Send {
        ready(None)
    }
    /// The payment; `Some(None)` where there is none.
    fn payment(&self, _: MovementId) -> impl Future<Output = Option<Option<PaymentFacts>>> + Send {
        ready(None)
    }
    /// Carries out one thing for a report.
    fn act(&self, _: &ReportOrder) -> impl Future<Output = Option<ReportDone>> + Send {
        ready(None)
    }
    /// Whether `support` has proved the caller to be this party for this member of staff.
    fn caller_proved(&self, _: StaffId, _: PartyId) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// Whether the money, disputes and recalls of the report have an end.
    fn ended(&self, _: FraudReportId) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// Whether the member of staff is this party or a relative of it.
    fn staff_related(&self, _: StaffId, _: PartyId) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
}
