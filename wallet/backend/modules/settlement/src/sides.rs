// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the comparison, the positions and the payments of staff need from others: connectors,
//! `ledger`, `movement`, `wallets`, `staff` and the watch.

use core::future::Future;

use kit_ids::Instant;

use crate::ports::{NoAnswer, Payment};

/// The head of a statement, as the connector or the part `worker` has read it.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "the fields of `statement`, settlement.md 2.5")]
pub struct Head {
    pub source: String,
    pub account_id: String,
    /// `account_statement`, `settlement_report`, `card_clearing` or `provider_entries`.
    pub kind: String,
    pub number: String,
    /// The number of the statement before, where the outside system counts.
    pub before: Option<String>,
    pub version: u32,
    pub business_date: String,
    pub currency: String,
    pub opening: i64,
    pub closing: i64,
    pub total_debit: i64,
    pub total_credit: i64,
    pub line_count: u32,
    pub covers_from: Instant,
    pub covers_to: Instant,
    pub calculated: Vec<String>,
    /// It came as a file; otherwise by call.
    pub by_file: bool,
    pub raw_hash: String,
    /// Two people who have accepted a corrected version (`CNX-052`).
    pub accepted_by: Option<(String, String)>,
}

/// One line of a statement.
#[derive(Debug, Clone)]
#[expect(
    missing_docs,
    reason = "the fields of `statement_line`, settlement.md 2.5"
)]
pub struct Entry {
    pub position: u32,
    pub external_ref: String,
    pub request_key: Option<String>,
    pub movement_reference: Option<String>,
    pub structured_reference: Option<String>,
    /// Money left the account.
    pub debit: bool,
    pub amount: i64,
    pub fee: Option<i64>,
    /// Currency and amount in the currency of the movement, where the line names them.
    pub named: Option<(String, i64)>,
    pub booked_at: Instant,
    pub value_date: String,
    pub entry_code: Option<String>,
    pub reverses_entry_ref: Option<String>,
}

/// A part of a statement.
#[derive(Debug, Clone)]
pub struct Part {
    /// The head, the same in each part.
    pub head: Head,
    /// Lines in the order of their positions.
    pub entries: Vec<Entry>,
    /// Nothing comes after it.
    pub last: bool,
}

/// Which statement is asked for.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "plain")]
pub struct Wanted {
    pub source: String,
    pub account_id: String,
    pub kind: String,
    pub business_date: String,
    /// The file that a person has brought.
    pub file_ref: Option<String>,
}

/// A movement that leaves or enters the system.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "named after `movement`")]
pub struct Crossing {
    pub movement_id: String,
    pub debit: bool,
    pub account_id: Option<String>,
    pub counterparty: Option<String>,
    pub amount: i64,
    pub currency: String,
    /// What the ledger expects in the statement, which can have another currency.
    pub expected: i64,
    pub expected_currency: String,
    pub reference: Option<String>,
    pub request_key: Option<String>,
    pub external_ref: Option<String>,
    pub structured_reference: Option<String>,
    /// The file, report or clearing of which the outside system shows only the sum.
    pub part_of: Option<String>,
    pub business_date: String,
    pub sent_at: Instant,
    /// After it the payment can no longer be executed.
    pub ends_at: Instant,
    /// `true` completed, `false` failed, nothing: nobody knows.
    pub completed: Option<bool>,
    /// A customer has paid for it.
    pub customer_paid: bool,
}

/// A part of the movements of a day.
#[derive(Debug, Clone)]
pub struct Crossings {
    /// The movements that crossed the border on this day or whose outcome became known on it.
    pub crossings: Vec<Crossing>,
    /// Where the next part begins; nothing after the last one.
    pub next: Option<String>,
}

/// What a source is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "settlement.md 15.3")]
pub enum Profile {
    Plain,
    Mirror,
    Transit,
}

/// The settings of a source for one business day, and its deadlines.
#[derive(Debug, Clone)]
pub struct Day {
    /// Accounts whose statements the day needs, each with its kind.
    pub accounts: Vec<(String, String)>,
    /// Rules of settlement.md 15.3 for this source.
    pub rules: Vec<u8>,
    /// `settlement.dateShift` as days of the calendar around this day.
    pub shift_days: u32,
    /// `settlement.tolerance`, in minor units.
    pub tolerance: i64,
    /// `settlement.autoMatchMax`, in minor units.
    pub auto_match_max: i64,
    /// What the source is.
    pub profile: Profile,
    /// The statements are of account `1000`: the day gets a booking.
    pub booked: bool,
    /// The currency of the source.
    pub currency: String,
    /// From then on a statement that is not there is late.
    pub late_at: Instant,
    /// `settlement.exceptionDeadline`, counted from now.
    pub due: Instant,
    /// The same where a customer was charged.
    pub due_charged: Instant,
}

/// The facts of a position, all from one moment.
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "settlement.md 4.5")]
pub struct Facts {
    pub owed_to_us: i64,
    pub owed_by_us: i64,
    pub in_flight: i64,
    /// `settlement.exposureDaily`.
    pub daily: i64,
    /// `settlement.refillDays`.
    pub refill_days: u32,
    /// Rises with every change of the ledger.
    pub seen: i64,
}

/// `settlement.exposureWarn`, in millionths.
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "plain")]
pub struct Shares {
    pub first: i64,
    pub second: i64,
}

/// What a counterparty or an account needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "settlement.md 5.5")]
pub enum Need {
    /// Money paid in advance: the rest, and the expected use until the next refill.
    Advance { rest: i64, expected_use: i64 },
    /// A settlement account: its balance, the need until the next supply, and the reserve.
    Supply { held: i64, need: i64, reserve: i64 },
    /// What the ledger owes and what the outside report says.
    Net { ledger: i64, reported: i64 },
}

/// A need with the accounts that a payment would use.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "plain")]
pub struct Needed {
    pub counterparty: String,
    pub currency: String,
    pub account_id: String,
    pub destination_id: String,
    pub need: Need,
}

/// The last proof of the backing (`wallet.GetSafeguarding`).
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "plain")]
pub struct Own {
    pub covered: bool,
    pub own_money: i64,
    pub proven_at: Instant,
}

/// The level of the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "resilience.md")]
pub enum Level {
    Normal,
    Safe,
    ReadOnly,
    Closed,
}

/// A movement that two people have signed, or that the law has judged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "settlement.md 15.4")]
pub struct Posting {
    /// The same order under the same name is the same movement, never a second one.
    pub name: String,
    /// `net_payment`, `supply`, `in_advance`, `cost`, `income_withdrawal`, `settled`, `unclear`,
    /// `return`, `reversal`, `network_settlement`, `network_cost`, `adjustment` or
    /// `dormancy_transfer`.
    pub purpose: String,
    /// The side of the bank account.
    pub debit: bool,
    pub amount: i64,
    pub currency: String,
    pub account_id: Option<String>,
    pub counterparty: Option<String>,
    pub destination_id: Option<String>,
    /// The movement or item that it is about.
    pub about: Option<String>,
    pub signers: Option<(String, String)>,
}

/// A decision of two people about money that is not a batch.
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "plain")]
pub struct Signing<'a> {
    pub first: &'a str,
    pub second: &'a str,
    pub purpose: &'a str,
    pub total: i64,
    pub currency: &'a str,
}

/// An item of `wallets` that is due (`STL-094`).
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "plain")]
pub struct Item {
    pub amount: i64,
    pub currency: String,
}

/// A part of a file.
#[derive(Debug, Clone)]
pub struct FilePart {
    /// The number of parts.
    pub parts: u32,
    /// The content in Base64.
    pub content: String,
    /// SHA-256 of the whole file, in hex.
    pub file_hash: String,
}

/// What this module tells others, each once under its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Errand {
    /// `StaffQueue.Put` into the queue `reconciliation`.
    QueuePut {
        /// The exception.
        exception: String,
        /// Its kind.
        kind: String,
        /// Its deadline.
        due_at: String,
        /// Money left a customer.
        charged: bool,
    },
    /// `StaffQueue.Withdraw`.
    QueueWithdraw {
        /// The exception.
        exception: String,
    },
    /// Tells staff or the watch.
    Alert {
        /// A code.
        reason: String,
        /// The exception or the counterparty.
        about: String,
        /// The highest level.
        highest: bool,
    },
    /// `movement.ReportResult` with the evidence of a statement.
    Report {
        /// The movement.
        movement: String,
        /// Executed, or certainly not.
        executed: bool,
        /// The reference of the line.
        evidence: String,
    },
    /// `wallet.PutStatement`: balance, and the items that nothing explains.
    PutStatement {
        /// The statement.
        statement: Box<crate::SettlementStatement>,
        /// Position, whether it is a debit, and amount.
        items: Vec<(i64, bool, i64)>,
    },
}

/// The outside systems and the modules that prove a payment.
pub trait Sides: Send + Sync + 'static {
    /// The lines of a statement behind a position; `None` if there is no such statement yet.
    fn statement(
        &self,
        wanted: &Wanted,
        after: u32,
    ) -> impl Future<Output = Result<Option<Part>, NoAnswer>> + Send;
    /// Whether two people have signed origin and hash of a file.
    fn signed_by_hand(
        &self,
        file_ref: &str,
        raw_hash: &str,
        signers: (&str, &str),
    ) -> impl Future<Output = bool> + Send;
    /// Whether the bank or network of this account also delivers straight to the watch
    /// (`SAF-005`). A statement that passed this cell is no such delivery; unknown is no.
    fn watch_receives(&self, source: &str, account_id: &str) -> impl Future<Output = bool> + Send;
    /// The movements of a source and day, in parts.
    fn crossings(
        &self,
        source: &str,
        business_date: &str,
        after: Option<&str>,
    ) -> impl Future<Output = Result<Crossings, NoAnswer>> + Send;
    /// The settings of a source for a day; `None` if they cannot be read.
    fn day(&self, source: &str, business_date: &str) -> impl Future<Output = Option<Day>> + Send;
    /// The facts of a position.
    fn position(
        &self,
        counterparty: &str,
        currency: &str,
    ) -> impl Future<Output = Result<Facts, NoAnswer>> + Send;
    /// `settlement.exposureWarn`.
    fn shares(&self) -> impl Future<Output = Option<Shares>> + Send;
    /// What counterparties and accounts need today.
    fn needs(&self) -> impl Future<Output = Result<Vec<Needed>, NoAnswer>> + Send;
    /// What is owed to one counterparty, by the ledger and by the outside report.
    fn owed(
        &self,
        counterparty: &str,
        currency: &str,
    ) -> impl Future<Output = Result<(i64, i64), NoAnswer>> + Send;
    /// The last proof of the backing.
    fn own_money(&self, currency: &str) -> impl Future<Output = Result<Own, NoAnswer>> + Send;
    /// The level of the platform; no answer is never the normal one.
    fn level(&self) -> impl Future<Output = Option<Level>> + Send;
    /// Whether the exit `settlement` is open for this counterparty: no stop order covers the exit,
    /// this module or the counterparty. No answer is no.
    fn exit_open(&self, counterparty: &str) -> impl Future<Output = bool> + Send;
    /// Checks both signatures, their rights and the second look above `staff.moneyStep`.
    fn may_sign(&self, signing: &Signing<'_>) -> impl Future<Output = bool> + Send;
    /// Submits a movement. The same name is the same movement.
    fn post(&self, posting: &Posting) -> impl Future<Output = Payment> + Send;
    /// An item that is due; `None` if there is none.
    fn item(&self, item_id: &str) -> impl Future<Output = Result<Option<Item>, NoAnswer>> + Send;
    /// Whether today is a business day, as `YYYY-MM-DD`; `None` on any other day and without an
    /// answer.
    fn business_day(&self) -> impl Future<Output = Option<String>> + Send;
    /// One part of a batch as a page, made in the part `worker` from this content (JSON) and
    /// [`crate::forms::BATCH`]; `None` if it makes no pages. The same content is the same file.
    fn pdf(
        &self,
        content: &str,
        part: u32,
    ) -> impl Future<Output = Result<Option<FilePart>, NoAnswer>> + Send;
    /// Does an errand; the same name is the same errand.
    fn errand(
        &self,
        name: &str,
        errand: &Errand,
    ) -> impl Future<Output = Result<(), NoAnswer>> + Send;
}
