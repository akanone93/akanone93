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
        (i64, i32, &'a [RowId]) -> (RowId, Option<RowId>, String);
    /// Locks the wallets of a payment and checks them.
    write CheckUse = "queries/check_use.sql":
        (&'a [RowId], &'a [bool], &'a [bool], &'a [String], bool) -> (String, Option<String>);
    /// Ties a hold of the ledger to its wallet.
    write NoteHold = "queries/note_hold.sql": (RowId, RowId, &'a str) -> (Option<String>);
    /// Sets a restriction.
    write Restrict = "queries/restrict.sql": (
        RowId, RowId, &'a str, &'a str, &'a str, &'a str, Option<&'a str>, Option<i64>,
        Option<&'a str>, &'a str, i32, Option<i64>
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
    read FindHold = "queries/find_hold.sql": (RowId) -> (RowId, String);
    /// The hash of the content of a request to the provider.
    read Content = "queries/content.sql": (&'a [u8]) -> (Vec<u8>);
    /// Whether a person holds a wallet.
    read IsHolder = "queries/is_holder.sql": (RowId, &'a str) -> (String);
    /// Which of these accounts belong to which wallet.
    read WalletsOfAccounts = "queries/wallets_of_accounts.sql":
        (&'a [RowId]) -> (RowId, Option<RowId>);
    /// Whether a change with this key of this module is still running.
    write ProbeRequest = "queries/probe_request.sql": (RowId, &'a str) -> (String);
    /// The stored answers under a key of a module.
    read StoredAnswers = "queries/stored_answers.sql":
        (RowId, &'a str) -> (String, Option<Vec<u8>>, Option<bool>);
    /// The sides of the restrictions that act now.
    read Sides = "queries/sides.sql": (RowId) -> (String);
    /// Refuses, after the ledger has booked, what leaves less than the smallest balance.
    write CheckMinimum = "queries/check_minimum.sql":
        (&'a [RowId], &'a [i64], &'a [i64]) -> (Option<String>);
    /// The amounts that orders still have to collect.
    write Due = "queries/due.sql": (RowId) -> (RowId, i64, i64, Option<i64>);
    /// Counts a hold for an order.
    write NoteCollected = "queries/note_collected.sql": (RowId, RowId, i64) -> (Option<String>);
    /// The holds of an order that still count.
    write OrderHolds = "queries/order_holds.sql": (RowId) -> (RowId);
    /// Balance and active holds of a wallet.
    read StateOf = "queries/state_of.sql": (RowId) -> (
        String, i64, i64, i64, Option<RowId>, Option<i64>, Option<String>, Option<i64>
    );
    /// The first answer of a key, or that there is none yet.
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    /// Keeps the first answer of a key.
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a str, &'a str) -> (Option<String>);
    /// Changes holders and who must approve.
    write SetHolders = "queries/set_holders.sql": (
        RowId, &'a str, i64, &'a [String], &'a [Option<String>], &'a str, bool, i64
    ) -> (String);
    /// The holders whose confirmation a change still waits for.
    read HoldersWaiting = "queries/holders_waiting.sql": (RowId, &'a str, i64) -> (String);
    /// Wallets as they are shown.
    read Views = "queries/views.sql": (&'a [RowId]) -> (
        RowId, String, String, String, String, String, String, String, i64, Option<i64>,
        Option<i64>, i64, bool, bool,
        Option<String>
    );
    /// The holders of a wallet.
    read Holders = "queries/holders.sql": (RowId) -> (
        String, String, Option<String>, String, Option<i64>, Option<i64>
    );
    /// The restrictions of a wallet that are not lifted.
    read Restrictions = "queries/restrictions.sql": (RowId) -> (
        RowId, RowId, String, String, Option<i64>, Option<i64>, String, String, Option<String>,
        i64, Option<i64>, Option<String>, String, String
    );
    /// One restriction.
    read OneRestriction = "queries/restriction.sql": (RowId) -> (
        RowId, RowId, String, String, Option<i64>, Option<i64>, String, String, Option<String>,
        i64, Option<i64>, Option<String>, String, String
    );
    /// The wallets that a person holds.
    read ByHolder = "queries/by_holder.sql": (
        &'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<RowId>, i64
    ) -> (RowId);
    /// The wallet with a number.
    read ByNumber = "queries/by_number.sql": (&'a str) -> (RowId);
    /// The wallets of an owner.
    read ByOwner = "queries/by_owner.sql": (
        &'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<RowId>, i64
    ) -> (RowId);
    /// Sets unused wallets dormant.
    write SweepDormant = "queries/sweep_dormant.sql":
        (i32, i32, &'a [RowId]) -> (RowId, String, String);
    /// Notes the notices that are due before a wallet becomes dormant.
    write NoticeDormancy = "queries/notice_dormancy.sql":
        (i32, &'a [i32], i32) -> (RowId, String, String);
    /// Wakes a dormant wallet.
    write Reactivate = "queries/reactivate.sql": (RowId, &'a str) -> (String);
    /// Takes a version of a statement of a safeguarded account once.
    write PutStatement = "queries/put_statement.sql":
        (RowId, &'a str, i32, &'a str, i64, i64, &'a str) -> (String);
    /// Blocks the wallets of a person who has died and ends the rights in others.
    write PartyDeceased = "queries/party_deceased.sql":
        (&'a str, bool) -> (RowId, String, bool);
    /// The hash of what an opening is based on.
    read EvidenceHash = "queries/evidence_hash.sql": (&'a str) -> (Vec<u8>);
    /// Whether one of these persons has died.
    read Gone = "queries/gone.sql": (&'a [String]) -> (String);
    /// Locks a wallet that is to be closed.
    write CloseCheck = "queries/close_check.sql": (RowId, i64) -> (String);
    /// What keeps a wallet open inside this module.
    read Obstacles = "queries/obstacles.sql": (RowId) -> (String, Option<RowId>);
    /// Closes an empty wallet whose account is closed.
    write Close = "queries/close.sql": (RowId) -> (String);
    /// Lets the database make a safeguarding proof.
    write Prove = "queries/prove.sql": (
        &'a str, Option<&'a str>, &'a str, &'a [RowId], &'a [i64], &'a [String], &'a [i32], i32,
        i32
    ) -> (Option<String>, Option<String>, Option<i32>, Option<bool>);
    /// One stored proof.
    read Proof = "queries/proof.sql": (&'a str, Option<&'a str>, Option<i32>) -> (
        Option<String>, i32, String, Option<String>, i64, i64, i64, i64, i64, i64, String, String,
        String, i64, Option<i64>
    );
    /// The claims of the next owners for the resolution pack.
    read PackClaims = "queries/pack_claims.sql": (&'a str, &'a str, &'a str, bool)
        -> (String, i64, String);
    /// What belongs to customers together, and what is on its way.
    read PackShared = "queries/pack_shared.sql": (&'a str, &'a str) -> (String, String, i64);
    /// The proofs of the last days.
    read PackProofs = "queries/pack_proofs.sql": (&'a str, &'a str)
        -> (String, i32, String, String, i64, i64, i64, i64);
    /// The free own money by the latest proofs.
    read FreeOwnMoney = "queries/free_own.sql": (&'a str) -> (Option<i64>);
    /// The proven days that a new statement changes.
    read ProvenDays = "queries/proven_days.sql": (&'a str, RowId, &'a str) -> (Option<String>);
    /// Creates the items of long dormant wallets.
    write SweepUnclaimed = "queries/sweep_unclaimed.sql":
        (i32, i32, &'a [RowId]) -> (Option<RowId>, Option<RowId>, Option<String>, Option<i64>);
    /// Accepts a claim.
    write ClaimUnclaimed = "queries/claim_unclaimed.sql":
        (RowId, RowId, &'a str, Option<&'a str>, Option<&'a str>, &'a [String]) -> (Option<String>);
    /// Releases a list for the authority.
    write ReleaseHandOver = "queries/release_hand_over.sql": (
        RowId, &'a [RowId], &'a str, &'a str, &'a str, i32, &'a [String], &'a [i64]
    ) -> (Option<String>);
    /// What must be booked for an item.
    write PrepareUnclaimed = "queries/prepare_unclaimed.sql": (RowId) -> (
        Option<String>, Option<String>, Option<RowId>, Option<RowId>, Option<String>, Option<i64>,
        Option<String>, Option<RowId>, Option<RowId>
    );
    /// Moves an item on after its booking.
    write BookedUnclaimed = "queries/booked_unclaimed.sql":
        (RowId, RowId, RowId) -> (Option<String>);
    /// Keeps the money of a payment that was not made.
    write FailedUnclaimed = "queries/failed_unclaimed.sql": (RowId) -> (Option<String>);
    /// The authority has the money.
    write CompletedHandOver = "queries/completed_hand_over.sql":
        (RowId, RowId) -> (Option<String>);
    /// The money is in unclaimed money again.
    write ReturnedUnclaimed = "queries/returned_unclaimed.sql":
        (RowId, RowId, RowId) -> (Option<String>);
    /// Items by ID, party, wallet and state, in the order of their IDs.
    read Unclaimed = "queries/unclaimed.sql": (
        Option<RowId>, Option<&'a str>, Option<RowId>, Option<&'a str>, Option<RowId>, i64
    ) -> (
        RowId, RowId, String, String, i64, Option<String>, Option<RowId>, Option<RowId>,
        Option<RowId>, Option<i64>, Option<String>, Option<String>, String
    );
    /// What the items of a list add up to.
    read ListAmounts = "queries/list_amounts.sql": (RowId) -> (String, Option<i64>);
    /// The wallets of an item.
    read WalletsOfItem = "queries/unclaimed_of.sql": (RowId) -> (RowId, Option<RowId>);
    /// Releases an estate with two signatures.
    write ReleaseEstate = "queries/release_estate.sql": (
        RowId, &'a str, &'a [RowId], &'a [i64], &'a [String], &'a str, &'a str, RowId, i32
    ) -> (Option<String>, Option<RowId>, Option<String>, Option<i64>);
    /// What must be booked for a part of an estate.
    write PrepareEstate = "queries/prepare_estate.sql": (RowId, i32) -> (
        Option<String>, Option<String>, Option<i64>, Option<String>, Option<RowId>,
        Option<Vec<RowId>>, Option<Vec<RowId>>, Option<Vec<i64>>
    );
    /// Moves a part of an estate on after its booking.
    write BookedEstate = "queries/booked_estate.sql":
        (RowId, i32, RowId, RowId) -> (Option<String>);
    /// Keeps the money of a share that was not paid.
    write FailedEstate = "queries/failed_estate.sql": (RowId, i32) -> (Option<String>);
    /// An estate with its latest signed release.
    read Estate = "queries/estate.sql":
        (RowId) -> (String, String, String, Vec<String>, String, String, RowId);
    /// The shares of an estate in their order.
    read EstateShares = "queries/estate_shares.sql":
        (RowId) -> (RowId, i32, i64, String, Option<RowId>);
    /// What a person who leaves has still to settle.
    read Obligations = "queries/obligations.sql": (&'a str) -> (Option<String>, Option<RowId>);
    /// The open wallets of an owner.
    read Owned = "queries/owned.sql": (&'a str) -> (RowId);
    /// Locks the open wallets of a person who leaves.
    write LockOf = "queries/lock_of.sql": (&'a str) -> (Option<RowId>, Option<RowId>);
    /// Closes a wallet of a person who leaves.
    write CloseLeaving = "queries/close_leaving.sql": (RowId,) -> (Option<String>);
    /// Money that came back for a closed wallet.
    write ReturnedToClosed = "queries/returned_to_closed.sql":
        (RowId, RowId, RowId) -> (Option<String>, Option<RowId>);
    /// Fixes the terms of a replacement.
    write FixReplacement = "queries/fix_replacement.sql":
        (&'a str, &'a str, i64, i64, &'a str, &'a str) -> (Option<String>);
    /// Finds or makes the successor of a wallet.
    write Succeed = "queries/succeed.sql": (RowId, RowId, &'a str) -> (
        Option<String>, Option<RowId>, Option<String>, Option<String>, Option<String>,
        Option<i64>, Option<i64>, Option<RowId>
    );
    /// Records a carried wallet and closes it.
    write Carried = "queries/carried.sql": (RowId, RowId, Option<RowId>) -> (Option<bool>);
    /// The next open wallets of a currency.
    read ToCarry = "queries/to_carry.sql": (&'a str, RowId, i64) -> (RowId,);
    /// The sums of a replacement.
    read ReplacementProof = "queries/replacement_proof.sql": (&'a str) -> (
        Option<i64>, Option<String>, Option<String>, Option<String>, Option<i64>
    );
}

kit_db::queries! {
    module = "wallet", list = CONNECTED;
    /// Records a movement in connected mode or finds it.
    write RunBegin = "queries/run_begin.sql": (RowId, &'a str) -> (String);
    /// Ends a movement, if its steps allow it.
    write RunEnd = "queries/run_end.sql": (RowId, &'a str, Option<&'a str>) -> (String);
    /// Records a step before its call or finds it.
    write StepRecord = "queries/step_record.sql":
        (RowId, i32, RowId, &'a str, &'a str) -> (String, RowId, String, Option<String>, Option<i64>);
    /// Moves a step on.
    write StepMove = "queries/step_move.sql":
        (RowId, i32, &'a str, Option<&'a [u8]>, Option<&'a str>, Option<i64>) -> (String);
    /// Sets the part of a refused posting aside.
    write StepPark = "queries/step_park.sql": (RowId, i32) -> (String);
    /// The number of the next prolonging.
    write StepNext = "queries/step_next.sql": (RowId) -> (i32);
    /// Records a hold that is asked for.
    write HoldAsk = "queries/hold_ask.sql": (RowId, RowId, i64, &'a str, i64) -> (String);
    /// Stores the answer about a hold.
    write HoldAnswer = "queries/hold_answer.sql":
        (RowId, &'a str, Option<&'a [u8]>, i64) -> (String);
    /// Uses, releases or marks a hold.
    write HoldMove = "queries/hold_move.sql": (RowId, &'a str) -> (String);
    /// Ties the wallet of the provider to a wallet.
    write TieRemote = "queries/tie_remote.sql": (RowId, &'a str) -> (String);
    /// Keeps the last balance of the provider.
    write NoteBalance = "queries/note_balance.sql":
        (RowId, &'a str, i64, i64, i64, i64) -> (bool);
    /// The hold of a movement.
    read HoldRead = "queries/hold_read.sql":
        (RowId) -> (String, RowId, Option<String>, i64, i64, String, bool);
    /// Holds that end before a time.
    read HoldsDue = "queries/holds_due.sql": (i64, i64) -> (RowId);
    /// The last balance of a wallet.
    read LastBalance = "queries/last_balance.sql": (RowId) -> (String, i64, i64, i64);
    /// The active restrictions that the provider states.
    read ProviderRestrictions = "queries/provider_restrictions.sql": (RowId) -> (RowId, String);
    /// Whether a change under this key may have reached the provider.
    read KeyBusy = "queries/key_busy.sql": (RowId) -> (i64);
    /// The reference of a wallet at the provider.
    read RemoteWallet = "queries/remote_wallet.sql": (RowId) -> (String);
    /// Wallets whose balance was not read since a time.
    read WatchDue = "queries/watch_due.sql": (i64, i64) -> (RowId);
}

kit_db::queries! {
    module = "wallet", list = BOTH;
    /// Fixes the period in which both currencies are shown.
    write FixPeriod = "queries/fix_period.sql": (&'a str, &'a str, &'a str) -> (String);
    /// An amount in the other currency, inside the period.
    read BothCurrencies = "queries/both_currencies.sql":
        (&'a str, i64, &'a str) -> (String, String, bool, i64);
}
