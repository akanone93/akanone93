// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The suite of the interface on the real module.

use core::future::Future;

use kit_contract::suite::{Bench, run};
use kit_contract::{ContractError, Operation};
use kit_errors::Code;
use merchants::{CASES, MerchantError, OPERATIONS};
use serde_json::Value;

use crate::world::World;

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

/// The findings of one part of the operations. That every code has a sample is the test of the
/// fake, which reads the same samples.
async fn part(number: usize) -> Vec<String> {
    let table: &'static [Operation] = OPERATIONS
        .chunks(OPERATIONS.len().div_ceil(PARTS))
        .nth(number)
        .unwrap();
    let all: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let own = |case: &Value| table.iter().any(|o| case["operation"] == o.name);
    let cases: Vec<Value> = all.into_iter().filter(own).collect();
    let shown: Vec<&str> = cases
        .iter()
        .filter_map(|case| case["refusal"]["code"].as_str())
        .collect();
    let elsewhere: Vec<Code> = MerchantError::codes()
        .iter()
        .copied()
        .filter(|code| !shown.contains(&code.to_string().as_str()))
        .collect();
    let cases = serde_json::to_string(&cases).unwrap();
    Box::pin(run::<_, MerchantError>(
        &Real,
        table,
        &cases,
        elsewhere.leak(),
    ))
    .await
}

const PARTS: usize = 9;

/// Each part is a test of its own, so that they run side by side.
macro_rules! parts {
    ($($name:ident $number:literal,)+) => {
        $(#[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            let findings = part($number).await;
            assert!(findings.is_empty(), "{}", findings.join("\n"));
        })+
    };
}

parts! {
    part_0_passes_the_suite 0,
    part_1_passes_the_suite 1,
    part_2_passes_the_suite 2,
    part_3_passes_the_suite 3,
    part_4_passes_the_suite 4,
    part_5_passes_the_suite 5,
    part_6_passes_the_suite 6,
    part_7_passes_the_suite 7,
    part_8_passes_the_suite 8,
}
