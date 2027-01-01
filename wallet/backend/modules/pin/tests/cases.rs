// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The samples of the PIN service fit the types of its calls and its errors.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use kit_contract::suite::forms;
use kit_contract::{ContractError, registered};
use kit_errors::{ModuleError, Registered};
use pin::{CASES, PinError, op};
use serde_json::{Value, json};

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

// Verifies: DLV-004. A refusal that is lost on the way would be told as a fault of the
// service, and the person would try again and lose the PIN.
#[test]
fn every_code_of_the_service_comes_back_as_its_own_error_with_its_next_step() {
    let choice = Some("access/pin_choice");
    let all = [
        ("PIN_WAIT", json!({"after": "30 s"}), None),
        ("PIN_LOCKED", json!({}), Some("access/recovery_start")),
        ("PIN_TOO_WEAK", json!({}), choice),
        ("PIN_USED_BEFORE", json!({}), choice),
        ("ENVELOPE_INVALID", json!({}), None),
        ("PIN_NOT_SET", json!({}), choice),
        ("PIN_WRONG", json!({"attemptsLeft": 2}), None),
        ("PIN_NOT_AVAILABLE", json!({"after": "5 s"}), None),
        ("PROOF_INVALID", json!({}), Some("access/further_proof")),
        ("PIN_ENTRIES_DIFFER", json!({}), choice),
        (
            "RECOVERY_WAITING",
            json!({"after": "60 s"}),
            Some("access/recovery_state"),
        ),
        (
            "GUARDIAN_NEEDED",
            json!({}),
            Some("access/waiting_for_phone"),
        ),
    ];
    assert_eq!(PinError::codes().len(), all.len());
    assert_eq!(PinError::documented(), PinError::codes());
    for (name, values, next_step) in all {
        let mut codes = PinError::codes().into_iter();
        let code = codes.find(|code| code.reason() == name).unwrap();
        let values = values.as_object().unwrap().clone();
        let error = PinError::build(code, values.clone()).unwrap().unwrap();
        let statement = error.statement();
        assert_eq!(Registered::from(statement.code).code(), code, "{name}");
        assert_eq!(statement.next_step, next_step, "{name}");
        assert_eq!(error.details(), values, "{name}");
        // What is written into a log names the code and none of the values.
        assert_eq!(error.to_string(), format!("{code} {name}"));
        assert_eq!(format!("{error:?}"), error.to_string());
    }
    let foreign = registered("WLT-0001").unwrap();
    assert!(
        PinError::build(foreign, serde_json::Map::new())
            .unwrap()
            .is_none()
    );
}
