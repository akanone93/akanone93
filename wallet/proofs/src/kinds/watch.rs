// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements of the watch and of the parts that keep a chain.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Common, DAY, Kind, Single};
use crate::value::money::Money;
use crate::words::{Balance, Currency, Hash, LedgerAccountId, Owner, Text, Word};

members! {
    /// `wallet-cover`: how much money of each account is proven.
    pub struct Cover {
        /// Number of the batch, without gaps.
        "n" n: u64,
        /// Number of the last permit contained in the amounts.
        "permits" permits: u64,
        /// The accounts.
        "accounts" accounts: Vec<Covered>,
    }
}

impl Kind for Cover {
    const TYP: &'static str = "wallet-cover";
    const MAX_BYTES: usize = 1024 * 1024;

    /// Two amounts for one account would let each reader choose.
    fn fits(&self, _: &Common) -> bool {
        let mut known = BTreeSet::new();
        self.accounts
            .iter()
            .all(|covered| known.insert(&covered.account))
    }
}

/// One account of a cover, written as `<ledger account>/<owner>/<currency>/<available>/<last
/// line>`.
#[derive(Clone, PartialEq, Eq)]
pub struct Covered {
    /// The ledger account.
    pub account: LedgerAccountId,
    /// Whose money it is.
    pub owner: Owner,
    /// The currency of the account, one that the library knows.
    pub currency: Currency,
    /// Proven available amount in the smallest unit.
    pub available: Balance,
    /// Sequence of the last line counted.
    pub last_line: u64,
}

impl Word for Covered {
    fn guess(text: &str) -> Option<Self> {
        let mut parts = text.split('/');
        let account = Word::guess(parts.next()?)?;
        let owner = Word::guess(parts.next()?)?;
        let currency = Currency::guess(parts.next()?)?;
        Money::new(0, currency.clone()).ok()?;
        let covered = Self {
            account,
            owner,
            currency,
            available: Word::guess(parts.next()?)?,
            last_line: Word::guess(parts.next()?)?,
        };
        parts.next().is_none().then_some(covered)
    }

    fn write(&self) -> String {
        let (account, owner) = (self.account.write(), self.owner.write());
        let currency = self.currency.write();
        format!(
            "{account}/{owner}/{currency}/{}/{}",
            self.available.write(),
            self.last_line
        )
    }
}

members! {
    /// `wallet-root`: the head of a chain at one moment. A root is never replaced.
    pub struct Root {
        /// The chain.
        "chain" chain: Text,
        /// Number of the root.
        "n" n: u64,
        /// Number of entries.
        "count" count: u64,
        /// Hash of the last entry.
        "head" head: Hash,
        /// Hash of the root before.
        "prev" prev: Hash,
    }
}

impl Kind for Root {
    const TYP: &'static str = "wallet-root";
    /// The time after which the key of a chain is exchanged.
    const LONGEST: u64 = 366 * DAY;
}

members! {
    /// `wallet-witness`: the second place has seen this root. It repeats the members of the root.
    pub struct Witness {
        /// The chain.
        "chain" chain: Text,
        /// Number of the root.
        "n" n: u64,
        /// Number of entries.
        "count" count: u64,
        /// Hash of the last entry.
        "head" head: Hash,
        /// Hash of the root before.
        "prev" prev: Hash,
    }
}

impl Kind for Witness {
    const TYP: &'static str = "wallet-witness";
    /// The time after which the key of the second place is exchanged.
    const LONGEST: u64 = 2 * 366 * DAY;
}

impl Single for Cover {}
impl Single for Root {}
impl Single for Witness {}
