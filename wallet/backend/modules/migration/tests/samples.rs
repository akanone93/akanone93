// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sample events of migration.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

use std::path::Path;

// Verifies: ARC-070, DLV-004.
#[test]
fn every_event_has_a_sample_that_its_type_reads() {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../registers/samples/migration"
    );
    let findings = kit_contract::suite::events::<migration::MigrationEvent>(Path::new(folder));
    assert_eq!(findings, Vec::<String>::new());
}
