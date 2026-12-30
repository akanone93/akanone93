// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module passes the suite of its interface; the operations of later steps answer
//! `FeatureDisabled`.

use core::future::{Future, ready};

use kit_contract::suite::{Bench, run};
use kit_contract::testing::Ask;
use kit_contract::{Body, ContractError, Door, Halted, Operation};
use kit_errors::Code;
use savings::{CASES, OPERATIONS, SavingsError};
use serde_json::Value;

use crate::world::World;

/// The operations of later steps; the list only gets shorter.
const LATER: &str = include_str!("later.txt");

struct Real;

impl Bench for Real {
    type Door = World;

    fn stage(&self, given: &str) -> impl Future<Output = World> + Send {
        crate::stage::stage(given.to_owned())
    }

    fn effects(&self, door: &World) -> impl Future<Output = usize> + Send {
        ready(crate::stage::effects(door) - door.marked())
    }
}

fn cases() -> Vec<Value> {
    serde_json::from_str(CASES).unwrap()
}

// Verifies: DLV-004, DLV-006.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite() {
    let built = |name: &str| !LATER.lines().any(|later| later == name);
    let table: Vec<Operation> = OPERATIONS
        .iter()
        .filter(|o| built(o.name))
        .copied()
        .collect();
    let samples: Vec<Value> = cases()
        .into_iter()
        .filter(|case| built(case["operation"].as_str().unwrap()))
        .collect();
    let shown: Vec<&str> = samples
        .iter()
        .filter_map(|case| case["refusal"]["code"].as_str())
        .collect();
    let elsewhere: Vec<Code> = SavingsError::codes()
        .iter()
        .copied()
        .filter(|code| !shown.contains(&code.to_string().as_str()))
        .collect();
    let samples = serde_json::to_string(&samples).unwrap();
    let run = run::<_, SavingsError>(&Real, table.leak(), &samples, elsewhere.leak());
    let findings = Box::pin(run).await;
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
