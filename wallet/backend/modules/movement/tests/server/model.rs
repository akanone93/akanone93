// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Any mix of payments and repeats against a model in memory.

use movement::MovementState;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

use crate::world::{World, key};

const START: i64 = 5_000;
/// The fixed fee of 500 with its tax.
const CHARGE: i64 = 575;

// Verifies: MOV-011, MOV-015 (P).
#[test]
fn any_mix_of_payments_keeps_the_balances_of_the_model() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let world = runtime.block_on(World::new());
    let steps = prop::collection::vec((0..3_usize, 1..3_usize, 1..3_000_i64, any::<bool>()), 1..12);
    let mut runner = TestRunner::new_with_rng(
        Config {
            cases: 8,
            failure_persistence: None,
            ..Config::default()
        },
        proptest::test_runner::TestRng::deterministic_rng(
            proptest::test_runner::RngAlgorithm::ChaCha,
        ),
    );
    runner
        .run(&steps, |steps| {
            runtime.block_on(async {
                let mut people = Vec::new();
                for _ in 0..3 {
                    people.push(world.person(START).await);
                }
                let mut model = [START; 3];
                for (from, step, amount, repeat) in steps {
                    let to = (from + step) % 3;
                    let Ok(quote) = world.quote(&people[from], people[to].wallet, amount).await
                    else {
                        assert!(model[from] < amount + CHARGE, "refused with funds");
                        continue;
                    };
                    let of_key = key(world.next());
                    let done = world
                        .submit(&people[from], &quote, of_key.clone(), true)
                        .await
                        .unwrap();
                    assert_eq!(done.state, MovementState::Completed);
                    model[from] -= amount + CHARGE;
                    model[to] += amount;
                    if repeat {
                        let again = world.submit(&people[from], &quote, of_key, true).await;
                        assert_eq!(again.unwrap().movement_id, done.movement_id);
                    }
                }
                for (person, wanted) in people.iter().zip(model) {
                    assert_eq!(world.available(person.wallet).await, wanted);
                }
                world.consistent();
            });
            Ok(())
        })
        .unwrap();
}
