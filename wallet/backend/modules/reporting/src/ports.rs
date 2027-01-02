// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from outside: its settings, the owner modules of its data, the
//! rights of staff, a store for its files, the way to an authority and a place for alerts.
//! Whatever a port does not know, it answers with [`Unavailable`] or with a refusal.

use core::future::Future;
use core::pin::Pin;
use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::Arc;

use kit_contract::{PersonalText, Token};
use kit_ids::{BusinessDate, Instant, PartyId, ReportId, StaffId};
use kit_money::Money;

use crate::{Definition, Fact, Total, delivered};

/// The port did not do what was asked, and nothing is known beyond that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unavailable;

/// The answer of a port.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T, Unavailable>> + Send + 'a>>;

/// What a check rule looks at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleTest {
    /// The file has a line.
    NotEmpty,
    /// No amount is below zero.
    NoNegative,
    /// No line has this category.
    NoCategory(String),
}

/// A check rule of the country pack or the institution.
#[derive(Clone, Debug)]
pub struct CheckRule {
    /// Code, as definitions name it.
    pub code: String,
    /// The test.
    pub test: RuleTest,
}

/// One due time of a return.
#[derive(Clone, Copy, Debug)]
pub struct Due {
    /// When the return is due.
    pub at: Instant,
    /// From when the owner is reminded, `report.reminderBefore` in business days.
    pub remind_at: Instant,
}

/// One entry of the calendar of returns.
#[derive(Clone, Debug)]
pub struct Obligation {
    /// Code of the entry.
    pub code: String,
    /// The definition whose report is owed.
    pub definition_code: String,
    /// Due times.
    pub due: Vec<Due>,
}

/// One scheduled run.
#[derive(Clone, Debug)]
pub struct Scheduled {
    /// Definition.
    pub definition_code: String,
    /// First day.
    pub from: BusinessDate,
    /// Last day.
    pub to: BusinessDate,
}

/// The totals of one account and currency of a closed day.
#[derive(Clone, Debug)]
pub struct GlTotal {
    /// Account code of the chart.
    pub account: String,
    /// Sum of the debits.
    pub debit: Money,
    /// Sum of the credits.
    pub credit: Money,
}

/// The day export of the ledger (`LED-085`).
#[derive(Clone, Debug)]
pub struct DayExport {
    /// Totals, in the order of the ledger.
    pub totals: Vec<GlTotal>,
    /// The control sum that the ledger states, in hexadecimal.
    pub control_sum: String,
}

/// `report.glMapping`.
#[derive(Clone, Debug)]
pub struct GlMapping {
    /// Version of the mapping.
    pub version: u32,
    /// Account code of the chart to account of the general ledger.
    pub accounts: BTreeMap<String, String>,
}

/// `report.warehouseMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarehouseMode {
    /// Nothing is extracted.
    Off,
    /// One file for each data set and day.
    DailyFiles,
    /// Not built: nothing leaves and the pass reports it.
    Stream,
}

/// The settings of the module. Values outside the bounds of the document are brought to
/// the nearest bound where they are used.
#[derive(Clone, Debug)]
pub struct Settings {
    /// `report.definitions`.
    pub definitions: Vec<Definition>,
    /// Check rules.
    pub rules: Vec<CheckRule>,
    /// `report.calendar`.
    pub calendar: Vec<Obligation>,
    /// The report of cash above the thresholds of the pack; none if the pack asks for none.
    pub cash: Option<CashReport>,
    /// `fees.yearlyStatement`: each customer gets a statement of the year.
    pub yearly_statement: bool,
    /// `taxes.residenceReports`: definition codes.
    pub residence_reports: Vec<String>,
    /// Runs whose schedule is due.
    pub scheduled: Vec<Scheduled>,
    /// `report.freshness`.
    pub freshness: Duration,
    /// `report.fileLifetime`.
    pub file_lifetime: Duration,
    /// `report.glMapping`. Without it no day is delivered.
    pub gl_mapping: Option<GlMapping>,
    /// `report.minGroupSize`.
    pub min_group_size: u32,
    /// `report.warehouseMode`.
    pub warehouse_mode: WarehouseMode,
    /// `report.retention`: how long a sent return and its file are kept at least. Where it
    /// is not known, they are never removed.
    pub retention: Option<Duration>,
    /// `report.sendAlertAfter`.
    pub send_alert_after: Duration,
    /// `report.maxAttempts`.
    pub max_attempts: u32,
    /// `report.concurrentRuns`.
    pub concurrent_runs: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            definitions: delivered(),
            rules: Vec::new(),
            calendar: Vec::new(),
            cash: None,
            yearly_statement: false,
            residence_reports: Vec::new(),
            scheduled: Vec::new(),
            freshness: Duration::from_secs(300),
            file_lifetime: Duration::from_hours(30 * 24),
            gl_mapping: None,
            min_group_size: 10,
            warehouse_mode: WarehouseMode::Off,
            retention: None,
            send_alert_after: Duration::from_hours(1),
            max_attempts: 3,
            concurrent_runs: 3,
        }
    }
}

/// Gives the settings that count at this moment.
pub trait Configuration: Send + Sync {
    /// The present settings.
    fn current(&self) -> Arc<Settings>;
}

impl Configuration for Arc<Settings> {
    fn current(&self) -> Arc<Settings> {
        Self::clone(self)
    }
}

/// When cash is reported to the authority.
#[derive(Clone, Debug)]
pub struct CashReport {
    /// `aml.cashReportThresholdPerson` and `aml.cashReportThresholdBusiness`, by currency. Cash
    /// in any other currency is reported whole.
    pub thresholds: Vec<(Money, Money)>,
    /// How many days, the reported one included, count together.
    pub window_days: u16,
    /// `aml.cashReportDays`: how many days after its day the report must have left.
    pub report_days: u16,
}

/// All fees, taxes and interest of one customer in one year.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YearlyStatement {
    /// The customer.
    pub party_id: PartyId,
    /// The year.
    pub year: i32,
    /// The sum of each service and currency.
    pub lines: Vec<(String, Money)>,
}

/// Hands statements to customers, as a letter in their language.
pub trait Statements: Send + Sync {
    /// Takes one. The same customer and year may come again after a fault and is one statement.
    fn send<'a>(&'a self, statement: &'a YearlyStatement) -> Answer<'a, ()>;
}

/// The confirmed tax residence of one customer and the balance at the end of a day.
#[derive(Clone, Debug)]
pub struct Residence {
    /// The customer.
    pub party_id: PartyId,
    /// Places of the confirmed declarations; empty if there is none.
    pub declared: Vec<String>,
    /// The place that the other data of the customer show.
    pub place: Option<String>,
    /// Balance.
    pub balance: Money,
    /// Version of this state.
    pub version: i64,
}

/// The owner modules of the data, through their interfaces. The module only reads.
pub trait Books: Send + Sync {
    /// Whether every business day from `from` to `to` is closed.
    fn closed(&self, from: BusinessDate, to: BusinessDate) -> Answer<'_, bool>;
    /// The totals that the owner itself states, per category and currency.
    fn totals<'a>(
        &'a self,
        data_set: &'a str,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Answer<'a, Vec<Total>>;
    /// Every record of one day.
    fn rows<'a>(&'a self, data_set: &'a str, day: BusinessDate) -> Answer<'a, Vec<Fact>>;
    /// The closed business days after `after`, oldest first and without a gap, at most 31.
    fn closed_after(&self, after: Option<BusinessDate>) -> Answer<'_, Vec<BusinessDate>>;
    /// The day export of a closed day.
    fn day_export(&self, day: BusinessDate) -> Answer<'_, DayExport>;
    /// Declarations and balances at the end of a day.
    fn residence(&self, day: BusinessDate) -> Answer<'_, Vec<Residence>>;
}

/// What `risk` prepared about a case and a second person of the group approved. It has no
/// `Debug`: nothing of it goes into a log.
pub struct Suspicion {
    /// The persons.
    pub party_ids: Vec<PartyId>,
    /// The movements.
    pub movement_ids: Vec<String>,
    /// The grounds as codes.
    pub grounds: Vec<String>,
    /// The reasoning.
    pub reasoning: PersonalText,
    /// By when the authority must have it.
    pub due_at: Instant,
}

/// The cases of `risk`.
pub trait Cases: Send + Sync {
    /// The approved report of suspicion of a case; none for any other case or ID.
    fn suspicion<'a>(&'a self, case_id: &'a str) -> Answer<'a, Option<Suspicion>>;
    /// Says that the report of a case was taken under this ID. Saying it again is no fault.
    fn taken<'a>(&'a self, case_id: &'a str, report: ReportId) -> Answer<'a, ()>;
}

/// What is known of a member of staff beyond the proof of the request.
pub trait Staff: Send + Sync {
    /// The areas of the person, for `confidential` reports of the own area.
    fn areas(&self, staff: StaffId) -> Answer<'_, Vec<String>>;
    /// Whether the person is one of these parties or related to one of them (`staff_link`).
    fn concerns<'a>(&'a self, staff: StaffId, parties: &'a [PartyId]) -> Answer<'a, bool>;
    /// Whether the person holds the permission now.
    fn holds<'a>(&'a self, staff: StaffId, permission: &'a str) -> Answer<'a, bool>;
    /// Counts an export of personal data and says whether PTY-043 allows it.
    fn export_personal(
        &self,
        staff: StaffId,
        second: Option<StaffId>,
        records: u64,
    ) -> Answer<'_, bool>;
}

/// Object storage. It sees only encrypted parts. `run` is the owner of a part: under another
/// owner a reference gives nothing. None of it is called while a transaction is open, but
/// [`Files::hand_out`].
pub trait Files: Send + Sync {
    /// A new reference of the store, without a call of it: it is written down before the part
    /// is stored. Nothing where there is no store.
    fn reference(&self) -> Option<String>;
    /// Stores one part under this reference.
    fn put<'a>(&'a self, run: &'a str, reference: &'a str, bytes: Vec<u8>) -> Answer<'a, ()>;
    /// Reads one part.
    fn get<'a>(&'a self, run: &'a str, reference: &'a str) -> Answer<'a, Vec<u8>>;
    /// Reads one part for a download. The transaction of the request is open then, so a store
    /// that is asked over the network answers [`Unavailable`].
    fn hand_out<'a>(&'a self, run: &'a str, reference: &'a str) -> Answer<'a, Vec<u8>>;
    /// Removes one part; a part that is not there is no fault.
    fn remove<'a>(&'a self, reference: &'a str) -> Answer<'a, ()>;
}

/// What became of a return that was handed to the connector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The authority has it and gave this receipt.
    Receipt(String),
    /// It certainly did not leave.
    NotSent,
    /// Nothing is known.
    Unknown,
}

impl Sent {
    /// A receipt that has no form is no receipt.
    pub(crate) fn checked(self) -> Self {
        match self {
            Self::Receipt(text) if text.len() > 200 || Token::parse(&text).is_err() => {
                Self::Unknown
            }
            other => other,
        }
    }
}

/// A way out: the connector `report_delivery`, the general ledger or the warehouse. Each
/// takes one reference once.
pub trait Delivery: Send + Sync {
    /// Sends the file under the reference.
    fn send<'a>(
        &'a self,
        reference: &'a str,
        obligation: &'a str,
        file: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = Sent> + Send + 'a>>;
}

/// What somebody has to be told. It carries codes and IDs only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alert {
    /// To the finance controller: a financial report differs from the ledger.
    LedgerDiffers(ReportId),
    /// To the owner: a return is due soon.
    DueSoon(String),
    /// To the compliance officer: a return is overdue.
    Overdue(String),
    /// A return has no receipt after `report.sendAlertAfter`.
    NoReceipt(String),
    /// To the authorised group only: a report of suspicion has no receipt after
    /// `report.sendAlertAfter`. It names nothing.
    GroupNoReceipt,
    /// A day cannot be mapped for the general ledger (`WLT-2555`).
    GlRefused(BusinessDate),
    /// A day of the general ledger has no receipt after `report.sendAlertAfter`.
    GlNoReceipt(BusinessDate),
    /// A file of the warehouse has no receipt after `report.sendAlertAfter`.
    WarehouseNoReceipt(BusinessDate),
    /// A read model differs from its owner.
    DataDiffers {
        /// Data set.
        data_set: String,
        /// Business day.
        day: BusinessDate,
    },
    /// Two events of one version have other content.
    EventConflict(String),
    /// A scheduled report is ready for this receiver.
    ReportFor(StaffId, ReportId),
    /// To the owner: a receiver no longer holds the rights and got nothing.
    ReceiverRemoved(StaffId, ReportId),
}

/// Takes alerts.
pub trait Alerts: Send + Sync {
    /// Raises one.
    fn raise(&self, alert: Alert) -> Answer<'_, ()>;
}
