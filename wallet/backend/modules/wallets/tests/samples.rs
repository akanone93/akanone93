// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sample events of the wallets, and what they say about shared interfaces and callers.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use kit_contract::shared::closure::op;
use kit_contract::suite::forms;
use kit_contract::{Module, Operation};
use wallets::provider;

// Verifies: ARC-070, DLV-004.
#[test]
fn every_event_has_a_sample_that_its_type_reads() {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../registers/samples/wallets"
    );
    let findings = kit_contract::suite::events::<wallets::WalletEvent>(Path::new(folder));
    assert_eq!(findings, Vec::<String>::new());
}

// Verifies: WAL-082, DLV-004.
#[test]
fn the_samples_of_a_closure_fit_the_shared_interface() {
    let samples = wallets::CLOSURE_CASES;
    assert_eq!(forms::<op::ListObligations>(samples), Vec::<String>::new());
    assert_eq!(forms::<op::Close>(samples), Vec::<String>::new());
    let other = samples.replace("closureId", "closure");
    assert_eq!(forms::<op::Close>(&other).len(), 2);
}

/// The modules that a table lets call this operation.
fn modules(table: &[Operation], name: &str) -> Vec<Module> {
    let operation = table.iter().find(|operation| operation.name == name);
    let access = operation.unwrap().access.iter();
    let mut modules: Vec<Module> = access.flat_map(|a| a.modules).copied().collect();
    modules.sort();
    modules
}

// Verifies: WAL-020.
#[test]
fn the_modules_that_reach_balances_are_those_that_may_call_the_wallets() {
    let changes = modules(wallets::OPERATIONS, "Open");
    let reads = modules(wallets::OPERATIONS, "Get");
    for operation in provider::OPERATIONS {
        let wanted = if operation.changes() {
            &changes
        } else {
            &reads
        };
        assert_eq!(&modules(provider::OPERATIONS, operation.name), wanted);
    }
}
