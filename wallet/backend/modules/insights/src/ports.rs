// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What other parts answer. Every answer may be missing, and a missing answer is never a yes:
//! until a part is joined, [`Unjoined`] answers for it and nothing is done.

use core::future::Future;
use core::pin::Pin;

use kit_ids::{CalendarDate, ConsentId, Instant, PartyId};
use kit_money::Money;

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

    fn erasure_late(&self, _: PartyId, _: Instant) -> Answer<'_, ()> {
        silent()
    }
}
