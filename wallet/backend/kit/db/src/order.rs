// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one order in which all modules lock rows.

use std::collections::BTreeSet;

use crate::{Module, RowId};

/// The modules in the order in which one transaction may lock their rows. A module that calls
/// another one inside its transaction comes first, and the ledger, whose rows are wanted most,
/// comes last. The number in `lock(…)` orders the tables of one module only.
pub const LOCK_ORDER: &[&str] = &[
    "market",
    "business",
    "agent",
    "merchant",
    "savings",
    "lending",
    "card",
    "payment",
    "transfer",
    "migration",
    "ops",
    "report",
    "trust",
    "support",
    "insight",
    "account",
    "onboarding",
    "message",
    "reach",
    "consent",
    "identity",
    "pin",
    "party",
    "risk",
    "config",
    "staff",
    "connector",
    "guard",
    "watch",
    "settlement",
    "movement",
    "pricing",
    "wallet",
    "ledger",
];

/// The place of a table: module, then the number of its locking query. A module that is not in
/// the list comes before all others, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Table {
    module: Option<usize>,
    name: &'static str,
    number: u16,
}

impl Table {
    pub(crate) fn new(module: Module, number: u16) -> Self {
        let name = module.name();
        Self {
            module: LOCK_ORDER.iter().position(|known| *known == name),
            name,
            number,
        }
    }
}

/// The locks that a transaction holds, as pairs of table and key.
#[derive(Default)]
pub(crate) struct Locks(BTreeSet<(Table, RowId)>);

impl Locks {
    /// Whether nothing is locked yet.
    pub(crate) fn are_none(&self) -> bool {
        self.0.is_empty()
    }

    /// The keys in ascending order, each once, or `None` if a new one comes before a held one.
    pub(crate) fn take(&mut self, table: Table, keys: &[RowId]) -> Option<Vec<RowId>> {
        let wanted: BTreeSet<RowId> = keys.iter().copied().collect();
        let last = self.0.last().copied();
        let in_order = |key: &RowId| {
            self.0.contains(&(table, *key)) || last.is_none_or(|last| (table, *key) > last)
        };
        if !wanted.iter().all(in_order) {
            return None;
        }
        self.0.extend(wanted.iter().map(|key| (table, *key)));
        Some(wanted.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(number: u8) -> RowId {
        RowId::new([number; 16])
    }

    fn table(name: &'static str, number: u16) -> Table {
        Table::new(Module::from_parts(name, "", ""), number)
    }

    // Verifies: ARC-023.
    #[test]
    fn keys_are_locked_in_ascending_order_whatever_the_caller_gives() {
        let mut locks = Locks::default();
        assert!(locks.are_none());
        let taken = locks.take(table("ledger", 1), &[key(9), key(2), key(9), key(5)]);
        assert_eq!(taken, Some(vec![key(2), key(5), key(9)]));
        assert!(!locks.are_none());
    }

    // Verifies: ARC-023.
    #[test]
    fn a_lock_that_comes_before_a_held_one_is_refused() {
        let mut locks = Locks::default();
        let second = table("ledger", 2);
        assert!(locks.take(second, &[key(5)]).is_some());
        assert_eq!(locks.take(second, &[key(4)]), None, "smaller key");
        assert_eq!(
            locks.take(second, &[key(4), key(6)]),
            None,
            "one smaller key among others"
        );
        assert_eq!(
            locks.take(table("ledger", 1), &[key(9)]),
            None,
            "earlier table"
        );
        assert_eq!(
            locks.take(second, &[key(5)]),
            Some(vec![key(5)]),
            "held already"
        );
        assert_eq!(
            locks.take(second, &[key(6)]),
            Some(vec![key(6)]),
            "larger key"
        );
        let later = table("ledger", 3);
        assert_eq!(
            locks.take(later, &[key(1)]),
            Some(vec![key(1)]),
            "later table"
        );
    }

    // Verifies: ARC-023.
    #[test]
    fn modules_lock_in_one_order_whatever_their_numbers_are() {
        let mut locks = Locks::default();
        assert!(locks.take(table("movement", 900), &[key(9)]).is_some());
        assert!(locks.take(table("ledger", 1), &[key(1)]).is_some());
        assert_eq!(locks.take(table("wallet", 1), &[key(1)]), None);
        assert_eq!(locks.take(table("unknown", 1), &[key(1)]), None);
        assert!(table("another", 9) < table("unknown", 1), "by name");
    }

    // Verifies: ARC-023.
    #[test]
    fn no_module_stands_twice_in_the_order() {
        let once: BTreeSet<_> = LOCK_ORDER.iter().collect();
        assert_eq!(once.len(), LOCK_ORDER.len());
    }
}
