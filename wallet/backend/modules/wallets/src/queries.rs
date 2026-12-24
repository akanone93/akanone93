// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "wallet", list = ALL;
    /// Opens a wallet or finds it.
    write Open = "queries/open.sql": (
        RowId, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str, RowId, &'a str, &'a [u8],
        i32, &'a [String], &'a [String], &'a [Option<String>], &'a [String]
    ) -> (String, Option<RowId>);
    /// Ties the account of the ledger to a new wallet.
    write SetAccount = "queries/set_account.sql": (RowId, RowId) -> (Option<String>);
    /// Accepts or declines a place as holder.
    write Answer = "queries/answer.sql": (RowId, &'a str, bool, i64) -> (String);
    /// Closes pending wallets whose time has passed.
    write SweepPending = "queries/sweep_pending.sql":
        (i64, i32) -> (RowId, Option<RowId>, String);
    /// Locks the wallets of a payment and checks them.
    write CheckUse = "queries/check_use.sql":
        (&'a [RowId], &'a [bool], &'a [bool], &'a [String]) -> (String, Option<String>);
    /// Ties a hold of the ledger to its wallet.
    write NoteHold = "queries/note_hold.sql": (RowId, RowId, &'a str) -> (Option<String>);
    /// Notes a change that the ledger has carried out.
    write NoteCarried = "queries/note_carried.sql": (&'a str, &'a str, &'a str) -> (Option<String>);
    /// Sets a restriction.
    write Restrict = "queries/restrict.sql": (
        RowId, RowId, &'a str, &'a str, &'a str, &'a str, Option<&'a str>, Option<i64>,
        Option<&'a str>, &'a str, i32
    ) -> (String);
    /// Lifts a restriction.
    write Lift = "queries/lift.sql":
        (RowId, &'a str, &'a str, Option<&'a str>, Option<&'a str>) -> (String, Option<RowId>);
    /// Changes who must approve a debit of a joint wallet.
    write SetSigning = "queries/set_signing.sql":
        (RowId, &'a str, &'a str, &'a [String]) -> (String);
    /// Wallets by their IDs.
    read Find = "queries/find.sql": (&'a [RowId]) -> (
        RowId, String, String, String, String, String, String, String, Option<RowId>
    );
    /// Which of these accounts belong to wallets.
    read AccountsOfWallets = "queries/accounts_of_wallets.sql": (&'a [RowId]) -> (Option<RowId>);
    /// The wallet of a hold.
    read FindHold = "queries/find_hold.sql": (RowId) -> (RowId);
    /// Whether a change was carried out before.
    read Carried = "queries/carried.sql": (&'a str, &'a str, &'a str) -> (String);
    /// Whether a person holds a wallet.
    read IsHolder = "queries/is_holder.sql": (RowId, &'a str) -> (String);
    /// The sides of the restrictions that act now.
    read Sides = "queries/sides.sql": (RowId) -> (String);
}
