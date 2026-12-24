// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::{Digest, RowId};

kit_db::queries! {
    module = "movement", list = ALL;
    /// Stores a quote.
    write PutQuote = "queries/put_quote.sql": (
        &'a [RowId], &'a [String], &'a [i64], &'a [String], &'a [i64], &'a [String]
    ) -> ();
    /// Stores a movement as received, or says why not.
    write Receive = "queries/receive.sql": (
        RowId, &'a str, &'a str, RowId, RowId, bool, Option<RowId>, &'a str, RowId, &'a str,
        &'a str, RowId, Digest, bool, i64, i64
    ) -> (String, Option<RowId>, Option<i64>);
    /// Holds a movement until the transaction ends.
    lock(10) LockMovement = "queries/lock_movement.sql": (&'a [RowId]) -> (Option<String>);
    /// Changes the state of a movement.
    write Step = "queries/step.sql":
        (RowId, &'a str, &'a str, Option<&'a str>, i64) -> (bool);
    /// Notes that a quote needs a second person.
    write NeedSecond = "queries/need_second.sql": (RowId, &'a str, &'a str) -> ();
    /// The rule that asks a second person for a quote, and its end.
    read Need = "queries/need.sql": (RowId) -> (String, i64, String);
    /// Records the decision of the second person.
    write Decide = "queries/decide.sql":
        (RowId, RowId, &'a str, &'a str, &'a str, Option<Digest>, i64) -> (String);
    /// The approval of the second person.
    read Approved = "queries/approved.sql": (RowId) -> (RowId);
    /// The movement of a key.
    read FindKey = "queries/find_key.sql": (&'a str, RowId) -> (RowId);
    /// Movements whose time for the second person has ended.
    read Overdue = "queries/overdue.sql": (i64, i64) -> (RowId);
    /// The hash of a content.
    read HashOf = "queries/hash.sql": (&'a str) -> (Digest);
    /// A quote by its ID.
    read FindQuote = "queries/find_quote.sql": (RowId) -> (
        String, i32, String, RowId, RowId, String, String, i64, i64, i64, i64, i64, i64, String
    );
    /// A movement by its ID: what it is.
    read Find = "queries/find.sql": (&'a [RowId]) -> (
        String, String, i32, String, Option<String>, String, String, RowId, RowId, String,
        String, i64, i64, i64, i64, i64
    );
    /// A movement by its ID: its charges, proof and times.
    read FindMore = "queries/find_more.sql": (&'a [RowId]) -> (
        Vec<String>, Vec<i64>, Vec<String>, RowId, RowId, Digest, Option<RowId>, Option<RowId>,
        i64, Option<i64>, String, RowId
    );
    /// The latest movement with the same source, destination and amount.
    read Recent = "queries/recent.sql": (RowId, RowId, i64, i64) -> (i64);
    /// Movements that wait to be carried out, the oldest first.
    read Open = "queries/open.sql": (i64, i64, i64, RowId) -> (RowId, i64);
    /// The changes of state of a movement, in their order.
    read Changes = "queries/changes.sql": (RowId) -> (Option<String>, String);
    /// The movement with a reference.
    read ByReference = "queries/by_reference.sql": (&'a str) -> (RowId);
    /// The movements of a party, the newest first.
    read ListOwn = "queries/list.sql": (
        &'a str, i64, RowId, i64, Option<&'a str>, Option<&'a str>, Option<&'a str>,
        Option<i64>, Option<i64>, Option<i64>, Option<i64>, Option<RowId>, Option<RowId>
    ) -> (RowId);
}
