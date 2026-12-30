// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the events of all modules have in common.

use serde_json::Value;

use crate::Misfit;

/// The events of one module, as [`events!`](crate::events) declares them.
pub trait EventSet: Sized {
    /// Every type with its major version, such as `ledger.journalPosted.v1`.
    const KINDS: &'static [&'static str];

    /// The type of this event.
    fn kind(&self) -> &'static str;

    /// The `data` of the envelope.
    fn data(&self) -> Value;

    /// Reads the `data` of a type; nothing for a type that this module does not declare. Ignores
    /// a field that a newer sender has added.
    ///
    /// # Errors
    /// The field that is missing or malformed.
    fn read(kind: &str, data: Value) -> Result<Option<Self>, Misfit>;
}
