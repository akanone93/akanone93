// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sample events of insights.

use std::path::Path;

// Verifies: DLV-004.
#[test]
fn every_event_has_a_sample_that_its_type_reads() {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../registers/samples/insights"
    );
    let findings = kit_contract::suite::events::<insights::InsightEvent>(Path::new(folder));
    assert_eq!(findings, Vec::<String>::new());
}
