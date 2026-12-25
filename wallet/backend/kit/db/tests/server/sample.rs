// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The queries of the two sample modules.

use kit_db::RowId;

kit_db::queries! {
    module = "sample", list = SAMPLE_QUERIES;
    /// Finds an item.
    read FindItem = "tests/server/queries/find_item.sql": (RowId) -> (String, i64, RowId);
    /// Adds an item.
    write AddItem = "tests/server/queries/add_item.sql": (RowId, &'a str, i64) -> ();
    /// Adds an item that names a cause itself.
    write AddItemWithCause = "tests/server/queries/add_item_with_cause.sql":
        (RowId, &'a str, i64, RowId) -> ();
    /// Changes the amount of an item.
    write ChangeItem = "tests/server/queries/change_item.sql": (RowId, i64) -> ();
    /// Adds a line of history.
    write AddMove = "tests/server/queries/add_move.sql": (RowId, RowId, i64) -> ();
    /// Adds an event.
    write AddEvent = "tests/server/queries/add_event.sql": (RowId, RowId) -> ();
    /// Adds a key.
    write AddKey = "tests/server/queries/add_key.sql": (RowId) -> ();
    /// Removes a key.
    write RemoveKey = "tests/server/queries/remove_key.sql": (RowId) -> ();
    /// Locks items.
    lock(20) LockItems = "tests/server/queries/lock_items.sql": (&'a [RowId]) -> (RowId, i64);
}

kit_db::queries! {
    module = "other", list = OTHER_QUERIES;
    /// Finds the amount of an item of the other module.
    read FindOther = "tests/server/queries/find_other.sql": (RowId) -> (i64);
}

pub(crate) mod tools {
    //! Queries that only the role for writing may run.

    kit_db::queries! {
        module = "sample", list = TOOL_QUERIES;
        /// Fails with a code.
        read FailWith = "tests/server/queries/fail_with.sql": (&'a str) -> (i64);
        /// The number of the process that serves this connection.
        read OwnProcess = "tests/server/queries/own_process.sql": () -> (i32);
        /// Waits for a number of milliseconds.
        read RestFor = "tests/server/queries/rest_for.sql": (i64) -> (i64);
    }
}
