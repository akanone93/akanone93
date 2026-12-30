// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What other parts answer. Every answer may be missing, and a missing answer is never a yes:
//! until a part is joined, [`Unjoined`] answers for it and nothing is done.

use core::future::Future;
use core::pin::Pin;

use kit_ids::{CalendarDate, ConsentId, Instant, PartyId};
use kit_money::{Currency, Money};

/// A part did not answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a part did not answer")]
pub struct Unavailable;

/// The answer of another part, when it comes.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T, Unavailable>> + Send + 'a>>;

/// What `consent.Check` and the records of the person say for the purpose `insights`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consented {
    /// The use may happen.
    Yes {
        /// The record that allows it.
        record: ConsentId,
        /// Whether a guardian gave it.
        by_guardian: bool,
    },
    /// The record holds but the use is barred for now, as by a restriction: nothing is shown
    /// or calculated, and nothing is deleted.
    Held,
    /// No record holds: never given, withdrawn or expired. Results are deleted.
    No,
}

/// Which way an entry goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Money in.
    In,
    /// Money out.
    Out,
}

impl Direction {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

/// The state of an entry. A later state has a higher rank.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryState {
    /// Not final.
    Pending,
    /// Done.
    Completed,
    /// Failed; counts as nothing, for ever.
    Failed,
}

impl EntryState {
    pub(crate) const fn rank(self) -> i16 {
        match self {
            Self::Pending => 1,
            Self::Completed => 2,
            Self::Failed => 3,
        }
    }
}

/// What an entry is, besides a payment or a receipt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// Spending or income.
    Plain,
    /// Cash taken out.
    CashWithdrawal,
    /// Between own accounts.
    OwnTransfer,
    /// A refund, return or reversal of another entry.
    Undo {
        /// The entry that it takes back.
        original: String,
    },
}

/// The other side of an entry.
#[derive(Clone, PartialEq, Eq)]
pub enum Counterparty {
    /// A party of the system.
    Party(PartyId),
    /// An external key: kept only as a keyed hash.
    Outside(String),
}

/// One entry of the account history, as this module reads it.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    /// The entry, a UUID.
    pub id: String,
    /// The account that it was booked on, an entity ID.
    pub account: String,
    /// The movement type.
    pub movement_type: String,
    /// The state.
    pub state: EntryState,
    /// The direction.
    pub direction: Direction,
    /// The amount, without sign.
    pub amount: Money,
    /// The day of booking.
    pub booked_on: CalendarDate,
    /// The other side.
    pub counterparty: Option<Counterparty>,
    /// The merchant category.
    pub merchant_category: Option<String>,
    /// The kind of biller.
    pub biller_kind: Option<String>,
    /// The kind of payee.
    pub payee: Option<String>,
    /// The words of the label. Personal text: read to classify, never kept or logged.
    pub label: Option<String>,
    /// What the entry is.
    pub kind: EntryKind,
}

/// Only the ID: the rest is data of a person.
impl core::fmt::Debug for Entry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Entry({})", self.id)
    }
}

/// Entries that are new or changed after a cursor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryPage {
    /// At most as many as were asked for.
    pub entries: Vec<Entry>,
    /// Where the next page begins.
    pub cursor: Option<String>,
    /// Whether more follow now.
    pub more: bool,
}

/// The balance of an account as its source gave it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Balance {
    /// What can be spent.
    pub amount: Money,
    /// Whether it is the balance of now. An old one marks a forecast and warns nobody.
    pub current: bool,
}

/// What an account is for, as far as this module asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holding {
    /// A wallet.
    Wallet,
    /// Savings.
    Savings,
    /// Any other account.
    Other,
}

/// What `credit_bureau` answers to `RequestReport` for the own view of a person.
#[derive(Clone, PartialEq, Eq)]
pub struct BureauReport {
    /// Whom the report is about.
    pub party: PartyId,
    /// The score.
    pub score: u32,
    /// The highest score of the scale.
    pub scale: u32,
    /// The state of the data.
    pub as_of: CalendarDate,
    /// The codes of the main factors, of [`crate::FACTOR_CODES`].
    pub factors: Vec<String>,
}

/// Nothing: a report is never written to a log.
impl core::fmt::Debug for BureauReport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("BureauReport")
    }
}

/// An account on which the person has the owner right.
#[derive(Clone, PartialEq, Eq)]
pub struct OwnAccount {
    /// The account, an entity ID.
    pub id: String,
    /// What it is for.
    pub holding: Holding,
    /// Absent where its source did not answer.
    pub balance: Option<Balance>,
}

/// Only the ID: a balance is data of a person.
impl core::fmt::Debug for OwnAccount {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "OwnAccount({})", self.id)
    }
}

/// A part that holds schedules, bills or instalments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Scheduled payments.
    Schedules,
    /// Bills.
    Bills,
    /// Instalments of credit.
    Lending,
}

impl Source {
    /// Every source of which a forecast needs an answer to be complete.
    pub const ALL: [Self; 3] = [Self::Schedules, Self::Bills, Self::Lending];

    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Schedules => "schedules",
            Self::Bills => "bills",
            Self::Lending => "lending",
        }
    }
}

/// A payment or receipt that is known to come.
#[derive(Clone, PartialEq, Eq)]
pub struct Upcoming {
    /// Whose it is. An item of another person is not used.
    pub party: PartyId,
    /// The account that it moves.
    pub account: String,
    /// The day on which it is due.
    pub due: CalendarDate,
    /// The amount, without sign.
    pub amount: Money,
    /// Money in or out.
    pub direction: Direction,
    /// The other side, where known.
    pub counterparty: Option<Counterparty>,
}

/// `UpcomingSource` of the document, implemented by the modules that hold what is to come.
pub trait UpcomingSource: Send + Sync {
    /// What is due for the person up to and including `until`.
    fn list_upcoming(&self, party: PartyId, until: CalendarDate) -> Answer<'_, Vec<Upcoming>>;
}

/// The parts that this module asks. `consent`, `parties`, `accounts` and the alerts of staff.
pub trait Others: Send + Sync {
    /// `consent.Check` for `insights`.
    fn consent(&self, party: PartyId) -> Answer<'_, Consented>;

    /// Whether the party is below `party.majorityAge`.
    fn minor(&self, party: PartyId) -> Answer<'_, bool>;

    /// `account.ListEntries` from a cursor.
    fn entries<'a>(
        &'a self,
        party: PartyId,
        cursor: Option<&'a str>,
        limit: u32,
    ) -> Answer<'a, EntryPage>;

    /// The accounts on which the person has the owner right, with their balances.
    fn accounts(&self, party: PartyId) -> Answer<'_, Vec<OwnAccount>>;

    /// `consent.Check` for `bureau_request`: whether it answers yes now.
    fn bureau_consent(&self, party: PartyId) -> Answer<'_, bool>;

    /// `credit_bureau.RequestReport` for the own view, which does not lower the score.
    /// `request` names this one attempt and is never used twice.
    fn bureau_report<'a>(&'a self, party: PartyId, request: &'a str) -> Answer<'a, BureauReport>;

    /// Tells staff that the median error of the forecasts of a week is above
    /// `insight.forecastAlert` (`INS-046`). Nothing about a person.
    fn forecast_off(&self, currency: Currency, median: Money) -> Answer<'_, ()>;

    /// Tells staff that a deletion is near its time (`INS-004`).
    fn erasure_late(&self, party: PartyId, due: Instant) -> Answer<'_, ()>;
}

/// The other parts before they are joined: none answers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unjoined;

fn silent<'a, T: Send + 'a>() -> Answer<'a, T> {
    Box::pin(core::future::ready(Err(Unavailable)))
}

impl Others for Unjoined {
    fn consent(&self, _: PartyId) -> Answer<'_, Consented> {
        silent()
    }

    fn minor(&self, _: PartyId) -> Answer<'_, bool> {
        silent()
    }

    fn entries<'a>(&'a self, _: PartyId, _: Option<&'a str>, _: u32) -> Answer<'a, EntryPage> {
        silent()
    }

    fn accounts(&self, _: PartyId) -> Answer<'_, Vec<OwnAccount>> {
        silent()
    }

    fn forecast_off(&self, _: Currency, _: Money) -> Answer<'_, ()> {
        silent()
    }

    fn bureau_consent(&self, _: PartyId) -> Answer<'_, bool> {
        silent()
    }

    fn bureau_report<'a>(&'a self, _: PartyId, _: &'a str) -> Answer<'a, BureauReport> {
        silent()
    }

    fn erasure_late(&self, _: PartyId, _: Instant) -> Answer<'_, ()> {
        silent()
    }
}
