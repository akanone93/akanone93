// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module passes the suite of its interface; the operations of later steps answer
//! `FeatureDisabled`.

use core::future::{Future, ready};

use kit_contract::suite::Bench;
use kit_contract::testing::Ask;
use kit_contract::{Body, Door, Halted, Operation};
use savings::{CASES, OPERATIONS};
use serde_json::Value;

use crate::world::World;

/// The operations of later steps; the list only gets shorter.
const LATER: &str = include_str!("later.txt");

struct Real;

impl Bench for Real {
    type Door = World;

    fn stage(&self, _given: &str) -> impl Future<Output = World> + Send {
        World::new()
    }

    fn effects(&self, _door: &World) -> impl Future<Output = usize> + Send {
        ready(0)
    }
}

fn cases() -> Vec<Value> {
    serde_json::from_str(CASES).unwrap()
}

// Verifies: DLV-004, DLV-006.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite() {
    let later: Vec<String> = cases()
        .iter()
        .filter(|case| LATER.lines().any(|name| case["operation"] == name))
        .map(|case| format!("{}: ", case["name"].as_str().unwrap()))
        .chain(LATER.lines().map(|name| format!("savings.{name}: ")))
        .collect();
    let mut findings = Box::pin(savings::suite::run(&Real)).await;
    findings.retain(|finding| !later.iter().any(|name| finding.starts_with(name)));
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

// Verifies: DLV-004.
#[tokio::test(flavor = "multi_thread")]
async fn the_operations_of_later_steps_are_switched_off() {
    let world = World::new().await;
    let cases = cases();
    for name in LATER.lines() {
        let case = cases
            .iter()
            .find(|c| c["operation"] == name && c.get("answer").is_some())
            .unwrap();
        let operation = Operation::find(OPERATIONS, name).unwrap();
        let mut ask = Ask::by(operation, operation.access.first().unwrap());
        if let Some(approval) = case["approval"]
            .as_str()
            .and_then(kit_contract::Approval::named)
        {
            ask = ask.showing(&[approval]);
        }
        let request = Body::new(case["request"].clone());
        let done = world.call(&ask.call().unwrap(), name, request).await;
        let code = match done {
            Err(Halted::Refused(refused)) => refused.failure.code().to_string(),
            _ => String::new(),
        };
        assert_eq!(code, "WLT-0013", "{name}");
    }
}
