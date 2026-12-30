// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The readers of §10.3 with good inputs for each.

use crate::{files, texts, wires};

/// One reader.
#[derive(Clone, Copy)]
pub struct Target {
    /// Its name, also that of its folder in `found/`.
    pub name: &'static str,
    /// Good inputs to begin with; the first is accepted.
    pub good: fn() -> Vec<Vec<u8>>,
    /// Reads an input and says in a few words what came of it. `accepted` stands first where it
    /// was taken. An error is a fault of the reader.
    pub read: fn(&[u8]) -> Result<String, String>,
}

impl core::fmt::Debug for Target {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name)
    }
}

/// The outcome of a reader that answers with something or nothing.
pub(crate) fn told(taken: bool, more: &str) -> String {
    format!("{} {more}", if taken { "accepted" } else { "refused" })
}

/// Fails where a value that was written and read again is another one.
pub(crate) fn same<T: PartialEq>(first: &T, again: Option<&T>) -> Result<(), String> {
    (again == Some(first))
        .then_some(())
        .ok_or_else(|| "read again, it is something else".to_owned())
}

/// Every reader.
#[must_use]
pub fn targets() -> Vec<Target> {
    [files::TARGETS, texts::TARGETS, wires::TARGETS].concat()
}
