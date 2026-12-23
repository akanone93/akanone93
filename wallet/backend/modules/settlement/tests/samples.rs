// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Settlement-Proprietary

//! The sample events of `settlement`.

use std::path::Path;

// Verifies: ARC-070, DLV-004.
#[test]
fn every_event_has_a_sample_that_its_type_reads() {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../registers/samples/settlement"
    );
    let findings = kit_contract::suite::events::<settlement::SettlementEvent>(Path::new(folder));
    assert_eq!(findings, Vec::<String>::new());
}
