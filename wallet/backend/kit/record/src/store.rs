// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The statements on the tables that every module has for its records.

use kit_db::{Digest, RowId};

kit_db::shared_queries! {
    list = record_checks;
    /// Creates the chain of an instance.
    write OpenChain = "queries/open_chain.sql": (&'a str, &'a str) -> ();
    /// Locks the chain until the transaction ends.
    write HoldChain = "queries/hold_chain.sql": (&'a str) -> (i64, Digest, i64);
    /// Adds a record.
    write AddRecord = "queries/add_record.sql": (&'a str, i64, &'a str, &'a str) -> ();
    /// Chains with records that the watch does not have.
    read WaitingChains = "queries/waiting_chains.sql": () -> (String, String, i64);
    /// Records after a number.
    read ReadAfter = "queries/read_after.sql": (&'a str, i64) -> (i64, String);
    /// One record.
    read ReadOne = "queries/read_one.sql": (&'a str, i64) -> (String);
    /// The head of a chain.
    read ChainHead = "queries/chain_head.sql": (&'a str) -> (i64, Digest, i64);
    /// Notes what the watch has.
    write MarkSent = "queries/mark_sent.sql": (&'a str, i64) -> ();
    /// Removes records that have been delivered.
    write Forget = "queries/forget_records.sql": (&'a str) -> ();
    /// Claims the delivery to the monitoring.
    write Claim = "queries/claim_forwarding.sql": (RowId) -> ();
    /// Ends the claim.
    write Release = "queries/release_forwarding.sql": (RowId) -> ();
    /// The next signals, noted as tried.
    write TrySignals = "queries/try_signals.sql": () -> (i64, String, i64, String, i32);
    /// Notes that the monitoring has a signal.
    write SignalSent = "queries/signal_sent.sql": (&'a str, i64) -> ();
}
