// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the delivered role of an auditor can reach, read from the declarations.

use kit_contract::{Caller, Effect};
use operations::OPERATIONS;

/// The rights of `ops` that the role `auditor` holds (operations document, section 14).
const AUDITOR: &[&str] = &[
    "wallet.ops.search",
    "wallet.ops.view",
    "wallet.ops.view.protected",
    "wallet.ops.audit.view",
    "wallet.ops.audit.export",
    "wallet.ops.system.view",
];

/// Changes that record nothing but the own customer views and exports of the caller.
const OWN_RECORDS: &[&str] = &[
    "SearchCustomers",
    "OpenCustomer",
    "CloseCustomer",
    "GetCustomerSection",
    "RevealValue",
    "RequestExport",
];

// Verifies: OPS-006.
#[test]
fn an_auditor_reaches_no_operation_that_changes_state() {
    let mut reached: Vec<&str> = OPERATIONS
        .iter()
        .filter(|operation| operation.effect != Effect::Reads)
        .filter(|operation| operation.permissions.iter().any(|p| AUDITOR.contains(p)))
        .map(|operation| operation.name)
        .collect();
    reached.sort_unstable();
    let mut wanted = OWN_RECORDS.to_vec();
    wanted.sort_unstable();
    assert_eq!(reached, wanted);
}

// Verifies: OPS-001.
#[test]
fn every_operation_of_staff_needs_a_right() {
    for operation in OPERATIONS {
        let staff = operation.access.iter().any(|a| a.caller == Caller::Staff);
        assert_eq!(
            staff,
            !operation.permissions.is_empty(),
            "{}",
            operation.name
        );
    }
}
