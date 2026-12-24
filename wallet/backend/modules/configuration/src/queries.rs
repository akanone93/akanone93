// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "config", list = ALL;
    /// Opens a draft release.
    write NewRelease = "queries/new_release.sql": (RowId, &'a str, &'a str, &'a str) -> ();
    /// Returns a release to draft, if it may still change.
    write TouchRelease = "queries/touch_release.sql": (RowId, Option<i64>) -> (i64);
    /// Marks a draft as checked.
    write MarkChecked = "queries/mark_checked.sql": (RowId) -> (i64);
    /// Writes a version.
    write AddVersion = "queries/add_version.sql": (
        RowId, RowId, &'a str, &'a str, i32, &'a [u8], Option<RowId>, &'a str, &'a str
    ) -> ();
    /// One release.
    read Release = "queries/release.sql":
        (RowId) -> (String, String, String, i64, Option<i64>, Vec<String>);
    /// One version.
    read Version = "queries/version.sql": (RowId) -> (
        RowId, String, String, i64, i32, Vec<u8>, String, Option<RowId>, String, String, String, i64
    );
    /// The documents of a release.
    read Members = "queries/members.sql": (RowId) -> (String, String, i64, Vec<u8>, String, RowId);
    /// The number of the newest snapshot.
    read Newest = "queries/newest.sql": () -> (i64);
    /// The documents of a snapshot.
    read InForce = "queries/in_force.sql": (i64) -> (String, String, i64, Vec<u8>, String, RowId);
}
