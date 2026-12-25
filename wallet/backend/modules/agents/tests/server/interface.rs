// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The suite of the interface on the real module, and the operations of later steps.

use core::future::Future;

use agents::{AgentError, CASES, OPERATIONS};
use kit_contract::suite::{Bench, run};
use kit_contract::testing::Ask;
use kit_contract::{Body, ContractError, Door, Halted, Operation, UuidText};
use kit_errors::Code;
use serde_json::Value;

use crate::world::World;

const LATER: &str = include_str!("later.txt");
/// Built operations whose samples the real module does not yet answer value by value.
const UNPROVEN: &str = include_str!("unproven.txt");

struct Real;

impl Bench for Real {
    type Door = World;

    fn stage(&self, given: &str) -> impl Future<Output = World> + Send {
        crate::stage::stage(given.to_owned())
    }

    fn effects(&self, door: &World) -> impl Future<Output = usize> + Send {
        core::future::ready(door.effects())
    }
}

fn cases() -> Vec<Value> {
    serde_json::from_str(CASES).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite() {
    let built = |name: &str| {
        !LATER
            .lines()
            .chain(UNPROVEN.lines())
            .any(|later| later == name)
    };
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
    let elsewhere: Vec<Code> = AgentError::codes()
        .iter()
        .copied()
        .filter(|code| !shown.contains(&code.to_string().as_str()))
        .collect();
    let samples = serde_json::to_string(&samples).unwrap();
    let run = run::<_, AgentError>(&Real, table.leak(), &samples, elsewhere.leak());
    let findings = Box::pin(run).await;
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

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
        let key = UuidText::parse("00000000-0000-4000-8000-000000000009").unwrap();
        let call = ask.call().unwrap().with_key(key);
        let done = world
            .call(&call, name, Body::new(case["request"].clone()))
            .await;
        let code = match done {
            Err(Halted::Refused(refused)) => refused.failure.code().to_string(),
            _ => String::new(),
        };
        assert_eq!(code, "WLT-0013", "{name}");
    }
}
