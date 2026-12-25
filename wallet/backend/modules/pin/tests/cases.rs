// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The samples of the PIN service fit the types of its calls and its errors.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use kit_contract::suite::forms;
use kit_contract::{ContractError, registered};
use pin::{CASES, PinError, op};
use serde_json::Value;

// Verifies: DLV-004, DLV-006.
#[test]
fn every_sample_fits_the_types_of_its_call() {
    let findings = [
        forms::<op::GetNumber>(CASES),
        forms::<op::CheckPin>(CASES),
        forms::<op::SetPin>(CASES),
        forms::<op::OpenRecovery>(CASES),
        forms::<op::StopRecovery>(CASES),
        forms::<op::ExpectPerson>(CASES),
        forms::<op::ApplyEntries>(CASES),
        forms::<op::GetState>(CASES),
        forms::<op::EndPin>(CASES),
        forms::<op::EndPhone>(CASES),
    ]
    .concat();
    assert_eq!(findings, Vec::<String>::new());
}

// Verifies: DLV-004.
#[test]
fn every_refusal_of_a_sample_is_an_error_with_the_same_values() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let mut built = 0;
    for refusal in cases.iter().filter_map(|case| case.get("refusal")) {
        let code = registered(refusal["code"].as_str().unwrap()).unwrap();
        let values = refusal.get("values").and_then(Value::as_object);
        let values = values.cloned().unwrap_or_default();
        let Some(error) = PinError::build(code, values.clone()).unwrap() else {
            continue;
        };
        assert_eq!(error.details(), values);
        built += 1;
    }
    assert!(built > 0);
}
