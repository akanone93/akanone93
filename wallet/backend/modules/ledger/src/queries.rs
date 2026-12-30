// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the ledger.

use kit_db::RowId;

kit_db::queries! {
    module = "ledger", list = ALL;
    /// Locks the balances of accounts that are not busy.
    lock(10) LockAccounts = "queries/lock_accounts.sql": (&'a [RowId]) -> (RowId);
    /// Opens an account or finds it.
    write OpenAccount = "queries/open_account.sql": (
        RowId, &'a str, &'a str, &'a str, &'a str, Option<&'a str>, &'a str, Option<i64>, bool
    ) -> (RowId);
    /// Changes the status of an account.
    write SetStatus = "queries/set_status.sql":
        (RowId, &'a str, &'a str, &'a str) -> (String, Option<String>);
    /// Closes an account.
    write CloseAccount = "queries/close_account.sql": (RowId, &'a str) -> (String);
    /// Marks an account as busy, or no longer.
    write SetBusy = "queries/set_busy.sql": (RowId, bool) -> (String);
    /// Rolls up waiting lines of these accounts, or of all.
    write RollUp = "queries/roll_up.sql": (Option<&'a [RowId]>) -> (i64);
    /// Finds accounts by their IDs.
    read FindAccounts = "queries/find_accounts.sql": (&'a [RowId]) -> (
        RowId, String, String, String, String, Option<String>, String, Option<i64>, bool, String,
        i64, Option<i64>
    );
    /// Accounts, oldest first.
    read ListAccountsUp = "queries/list_accounts_up.sql": (
        Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, i64, RowId, i64
    ) -> (
        RowId, String, String, String, String, Option<String>, String, Option<i64>, bool, String,
        i64, Option<i64>
    );
    /// Accounts, newest first.
    read ListAccountsDown = "queries/list_accounts_down.sql": (
        Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, i64, RowId, i64
    ) -> (
        RowId, String, String, String, String, Option<String>, String, Option<i64>, bool, String,
        i64, Option<i64>
    );
    /// Accounts of one owner, oldest first.
    read ListAccountsOfOwnerUp = "queries/list_accounts_of_owner_up.sql": (
        Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, i64, RowId, i64,
        &'a str
    ) -> (
        RowId, String, String, String, String, Option<String>, String, Option<i64>, bool, String,
        i64, Option<i64>
    );
    /// Accounts of one owner, newest first.
    read ListAccountsOfOwnerDown = "queries/list_accounts_of_owner_down.sql": (
        Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>, i64, RowId, i64,
        &'a str
    ) -> (
        RowId, String, String, String, String, Option<String>, String, Option<i64>, bool, String,
        i64, Option<i64>
    );
    /// Stores a journal.
    write Post = "queries/post.sql": (
        RowId, &'a [&'a str], RowId, Option<RowId>, Option<&'a str>, Option<&'a str>, i32, i32,
        &'a [RowId], &'a [&'a str], &'a [i64], &'a [&'a str], &'a [RowId], &'a [i64],
        &'a [&'a str], &'a [bool]
    ) -> (
        String, Option<RowId>, Option<i64>, Option<RowId>, Option<String>, Option<String>,
        Option<i64>, Option<Vec<Option<i64>>>, Option<Vec<Option<i64>>>
    );
    /// Makes the transaction impossible to complete.
    write RefuseAll = "queries/refuse_all.sql": () -> (String);
    /// Finds a journal.
    read FindJournal = "queries/find_journal.sql": (RowId) -> (
        RowId, String, RowId, String, String, Option<RowId>, String, String, i64, Option<i64>
    );
    /// The lines of a journal.
    read LinesOfJournal = "queries/lines_of_journal.sql": (RowId) -> (
        RowId, i32, RowId, String, i64, String, Option<i64>, Option<i64>, i64
    );
    /// Places a hold.
    write PlaceHold = "queries/place_hold.sql": (
        RowId, RowId, i64, &'a str, RowId, i64, &'a str, &'a str, &'a str, i64
    ) -> (String, Option<RowId>, Option<i64>);
    /// Gives back an amount of a hold.
    write ReleaseHold = "queries/release_hold.sql":
        (RowId, Option<i64>, Option<&'a str>, &'a str) -> (String);
    /// Moves the end of a hold.
    write ExtendHold = "queries/extend_hold.sql": (RowId, i64, &'a str, &'a str, i64) -> (String);
    /// Ends holds whose time has passed.
    write SweepHolds = "queries/sweep_holds.sql":
        (i32) -> (RowId, RowId, String, i64, String, i64);
    /// The accounts of holds.
    read AccountsOfHolds = "queries/accounts_of_holds.sql": (&'a [RowId]) -> (RowId);
    /// A hold after the change with a key.
    read ChangeOfHold = "queries/change_of_hold.sql": (&'a str) -> (
        RowId, RowId, i64, String, i64, i64, String, RowId, i64, String, i64, i64, i64, i64, i64
    );
    /// A hold after its capture by a journal.
    read CaptureOfHold = "queries/capture_of_hold.sql": (RowId, RowId) -> (
        RowId, RowId, i64, String, i64, i64, String, RowId, i64, String, i64, i64, i64, i64, i64
    );
    /// Present balances.
    read Balances = "queries/balances.sql": (&'a [RowId]) -> (
        RowId, String, i64, i64, i64, i64, i64
    );
    /// The time by the clock of the database.
    read Now = "queries/now.sql": () -> (i64);
    /// Opens the next business day if a later one than the open one is due.
    write TurnDay = "queries/turn_day.sql": (&'a str) -> (Option<String>);
    /// Lines of one account, oldest first.
    read LinesOfAccountUp = "queries/lines_of_account_up.sql": (
        Option<RowId>, Option<RowId>, Option<&'a str>, Option<&'a str>, i64, RowId, i32, i64
    ) -> (RowId, i32, RowId, String, i64, String, Option<i64>, Option<i64>, i64);
    /// Lines of one account, newest first.
    read LinesOfAccountDown = "queries/lines_of_account_down.sql": (
        Option<RowId>, Option<RowId>, Option<&'a str>, Option<&'a str>, i64, RowId, i32, i64
    ) -> (RowId, i32, RowId, String, i64, String, Option<i64>, Option<i64>, i64);
    /// Lines of one movement, oldest first.
    read LinesOfMovementUp = "queries/lines_of_movement_up.sql": (
        Option<RowId>, Option<RowId>, Option<&'a str>, Option<&'a str>, i64, RowId, i32, i64
    ) -> (RowId, i32, RowId, String, i64, String, Option<i64>, Option<i64>, i64);
    /// Lines of one movement, newest first.
    read LinesOfMovementDown = "queries/lines_of_movement_down.sql": (
        Option<RowId>, Option<RowId>, Option<&'a str>, Option<&'a str>, i64, RowId, i32, i64
    ) -> (RowId, i32, RowId, String, i64, String, Option<i64>, Option<i64>, i64);
    /// Lines of all accounts, oldest first.
    read LinesByTimeUp = "queries/lines_by_time_up.sql": (
        Option<RowId>, Option<RowId>, Option<&'a str>, Option<&'a str>, i64, RowId, i32, i64
    ) -> (RowId, i32, RowId, String, i64, String, Option<i64>, Option<i64>, i64);
    /// Lines of all accounts, newest first.
    read LinesByTimeDown = "queries/lines_by_time_down.sql": (
        Option<RowId>, Option<RowId>, Option<&'a str>, Option<&'a str>, i64, RowId, i32, i64
    ) -> (RowId, i32, RowId, String, i64, String, Option<i64>, Option<i64>, i64);
    /// Whether a moment lies in the last 13 months.
    read IsPastMoment = "queries/is_past_moment.sql": (i64) -> (bool);
    /// Booked balances at the end of a day.
    read BalancesOfDay = "queries/balances_of_day.sql":
        (&'a [RowId], &'a str) -> (RowId, String, i64);
    /// Booked balances at a moment.
    read BalancesAt = "queries/balances_at.sql": (&'a [RowId], i64) -> (RowId, String, i64);
    /// A business day with the result of its proof.
    read FindDay = "queries/find_day.sql":
        (&'a str) -> (String, String, i64, Option<String>);
    /// Takes a key of a caller for this transaction.
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    /// Keeps the first answer of a key.
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a str, &'a str) -> (String);
    /// Journals that wait for the seal, oldest first, with what the seal covers.
    read UnsealedContents = "queries/unsealed_contents.sql": (i64) -> (RowId, String);
    /// The last block.
    read ChainHead = "queries/chain_head.sql": () -> (i64, Vec<u8>);
    /// The highest number of a block that is named anywhere.
    read ChainLength = "queries/chain_length.sql": () -> (i64);
    /// The root of one block.
    read RootOfBlock = "queries/root_of_block.sql": (i64) -> (Vec<u8>);
    /// Blocks in a range.
    read Blocks = "queries/blocks.sql": (i64, i64) -> (
        i64, RowId, RowId, i32, Vec<u8>, Vec<u8>, String, Vec<u8>
    );
    /// The journals of the blocks in a range.
    read BlockContents = "queries/block_contents.sql":
        (i64, i64) -> (i64, i32, RowId, Option<String>);
    /// The first block whose root differs from the one that was written down for the watch.
    read BrokenRoot = "queries/broken_root.sql": () -> (Option<i64>);
    /// The block with this root.
    read BlockOfRoot = "queries/block_of_root.sql": (&'a [u8]) -> (i64);
    /// Journals that are neither sealed nor waiting for the seal.
    read LooseJournals = "queries/loose_journals.sql": () -> (RowId);
    /// The accounts of the journals of a block.
    read AccountsOfBlock = "queries/accounts_of_block.sql": (i64) -> (RowId);
    /// The accounts of journals.
    read AccountsOfJournals = "queries/accounts_of_journals.sql":
        (&'a [RowId]) -> (RowId, RowId);
    /// The first block with a journal of this day or a later one.
    read FirstBlockSince = "queries/first_block_since.sql": (&'a str) -> (Option<i64>);
    /// Adds a block.
    write AddBlock = "queries/add_block.sql":
        (i64, &'a [u8], &'a [u8], &'a str, &'a [u8], &'a [RowId]) -> (String);
    /// Writes down the present root.
    write MakeRoot = "queries/make_root.sql": () -> (Option<i64>);
    /// Roots that the watch has not got yet.
    read WaitingRoots = "queries/waiting_roots.sql": () -> (i64, i64, Vec<u8>, Vec<u8>);
    /// Notes that the watch has got a root.
    write MarkHanded = "queries/mark_handed.sql": (i64) -> (i64);
    /// Whether the seal or the roots are more than 15 minutes late.
    read SealLag = "queries/seal_lag.sql": () -> (bool, bool);
    /// Starts a proof.
    write StartProof = "queries/start_proof.sql":
        (&'a str, Option<&'a str>, Option<&'a str>) -> (Option<i64>);
    /// A proof.
    read FindProof = "queries/find_proof.sql":
        (i64) -> (String, String, String, String, i64, Option<i64>);
    /// The newest proof that has a result.
    read NewestProof = "queries/newest_proof.sql": () -> (i64);
    /// What a proof has found.
    read Differences = "queries/differences.sql": (i64) -> (
        String, Option<i64>, Option<RowId>, Option<String>, Option<i64>, Option<i64>
    );
    /// Proofs that wait for their result.
    read RunningProofs = "queries/running_proofs.sql": () -> (i64);
    /// Takes a proof that waits for its result.
    write TakeProof = "queries/take_proof.sql": (i64) -> (bool);
    /// Stores the result of a proof and blocks the accounts concerned.
    write FinishProof = "queries/finish_proof.sql": (
        i64, &'a [&'a str], &'a [Option<RowId>], &'a [Option<RowId>], &'a [Option<i64>],
        &'a [Option<&'a str>], &'a [Option<i64>], &'a [Option<i64>]
    ) -> (RowId, String);
    /// The checks of the books.
    read CheckBooks = "queries/check_books.sql": (&'a str) -> (
        String, Option<RowId>, Option<RowId>, Option<String>, Option<i64>, Option<i64>
    );
    /// Days that are to be closed.
    read ClosingDays = "queries/closing_days.sql": (i64) -> (String, Option<i64>);
    /// Writes the closing balances and totals of a day.
    write SettleDay = "queries/settle_day.sql": (&'a str) -> (String);
    /// Closes a proven day.
    write CloseDay = "queries/close_day.sql": (&'a str) -> (String);
    /// A business day as a caller sees it.
    read DayView = "queries/day_view.sql": (&'a str) -> (String, String, i64, Option<String>);
    /// Business days, oldest first.
    read DaysUp = "queries/days_up.sql": (
        Option<&'a str>, Option<&'a str>, Option<&'a str>, i64
    ) -> (String, String, i64, Option<String>);
    /// Business days, newest first.
    read DaysDown = "queries/days_down.sql": (
        Option<&'a str>, Option<&'a str>, Option<&'a str>, i64
    ) -> (String, String, i64, Option<String>);
    /// The totals of days per account code and currency.
    read TotalsOfDays = "queries/totals_of_days.sql":
        (&'a [&'a str]) -> (String, String, String, i64, i64);
}
