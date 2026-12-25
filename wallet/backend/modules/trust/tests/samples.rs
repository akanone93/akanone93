// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sample events of trust and its samples of a closure.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

use std::path::Path;

use kit_contract::shared::closure::op;
use kit_contract::suite::forms;

// Verifies: ARC-070, DLV-004.
#[test]
fn every_event_has_a_sample_that_its_type_reads() {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../registers/samples/trust"
    );
    let findings = kit_contract::suite::events::<trust::TrustEvent>(Path::new(folder));
    assert_eq!(findings, Vec::<String>::new());
}

// Verifies: DLV-004.
#[test]
fn the_samples_of_a_closure_fit_the_shared_interface() {
    let samples = trust::CLOSURE_CASES;
    assert_eq!(forms::<op::ListObligations>(samples), Vec::<String>::new());
    assert_eq!(forms::<op::Close>(samples), Vec::<String>::new());
    let other = samples.replace("closureId", "closure");
    assert_eq!(forms::<op::Close>(&other).len(), 1);
}
