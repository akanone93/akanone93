// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Random sequences against small models: states, reports, returns, reversals and approvals.

use std::collections::BTreeMap;

use kit_contract::Hash;
use movement::{Class, Fault, MovementError, MovementState, SubmitRequest, op};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRng, TestRunner};

use crate::cancel::{cancel, counted, late, reservation, waiting};
use crate::proofs_owned::by_hand;
use crate::receiving::{report, setting, statement};
use crate::reversal::reverse;
use crate::sea::{Say, uuid};
use crate::states::arrows;
use crate::world::{World, key};

/// Runs `test` on `cases` drawn inputs, the same ones each time.
pub(crate) fn drawn<S: Strategy>(cases: u32, inputs: &S, test: impl Fn(S::Value)) {
    let algorithm = proptest::test_runner::RngAlgorithm::ChaCha;
    let config = Config {
        cases,
        failure_persistence: None,
        ..Config::default()
    };
    let mut runner = TestRunner::new_with_rng(config, TestRng::deterministic_rng(algorithm));
    let done = runner.run(inputs, |input| {
        test(input);
        Ok(())
    });
    done.unwrap();
}

pub(crate) fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

const FINAL: [&str; 5] = ["completed", "refused", "failed", "cancelled", "expired"];

// Verifies: MOV-016, MOV-017 (M).
#[test]
fn a_random_walk_never_leaves_the_diagram_nor_a_final_state() {
    let runtime = runtime();
    let world = runtime.block_on(World::new());
    let arrows = arrows();
    let states: Vec<&str> = MovementState::ALL.iter().map(|one| one.code()).collect();
    let walk = prop::collection::vec((0..states.len(), 0..states.len(), any::<bool>()), 40);
    let facts = "state || ' ' || amount || ' ' || party || ' ' || coalesce(reason, '-')";
    let reached = std::cell::RefCell::new(std::collections::BTreeSet::new());
    drawn(8, &walk, |walk| {
        // A movement that was stored and not carried out: every way is open to it.
        let id = runtime.block_on(async {
            let (alice, bob) = (world.person(10_000).await, world.person(0).await);
            let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
            world.engine.stop_at(1);
            let stopped = world.submit(&alice, &quote, key(world.next()), true).await;
            world.engine.stop_at(0);
            assert!(stopped.is_err());
            let found =
                "SELECT id FROM movement.movement ORDER BY created_ms DESC, id DESC LIMIT 1";
            world.db.ask(found).trim().to_owned()
        });
        let of = |what: &str| {
            let asked = format!("SELECT {what} FROM movement.movement WHERE id = '{id}'");
            world.db.ask(&asked).trim().to_owned()
        };
        // The model is one word; the walk tries every pair, also from states it is not in.
        let mut model = of("state");
        for (from, to, honest) in walk {
            let from = if honest {
                model.clone()
            } else {
                states[from].to_owned()
            };
            let to = states[to];
            let before = of(facts);
            // A refusal and a failure have a reason, nothing else has one.
            let why = if matches!(to, "refused" | "failed") {
                "'WLT-1117'"
            } else {
                "NULL"
            };
            let change = format!("SELECT movement.step('{id}', '{from}', '{to}', {why}, 1)");
            let done = by_hand(&world, &[&change])
                .is_ok_and(|said| said.lines().any(|line| line.trim() == "t"));
            // From a state to itself nothing changes.
            if done && from != to {
                let step = (from.as_str(), to);
                assert_eq!(from, model, "{step:?}");
                assert!(arrows.contains(&step), "{step:?}");
                to.clone_into(&mut model);
            }
            assert_eq!(of("state"), model, "{from} {to}");
            if !done || FINAL.contains(&from.as_str()) {
                assert_eq!(of(facts), before, "{from} {to}");
            }
            // Not even the owner of the tables jumps out of the diagram.
            let jump = format!("UPDATE movement.movement SET state = '{to}' WHERE id = '{id}'");
            if !arrows.contains(&(model.as_str(), to)) && model != to {
                assert!(world.db.psql("postgres", &[&jump]).is_err(), "{model} {to}");
            }
        }
        // The history of the database is a path of the diagram from the first state.
        let steps = world.db.ask(&format!(
            "SELECT string_agg(coalesce(from_state, '-') || '>' || to_state, ' ' ORDER BY seq) \
             FROM movement.transition WHERE movement_id = '{id}'"
        ));
        reached.borrow_mut().insert(model.clone());
        let mut last = "-";
        for step in steps.split_whitespace() {
            let (from, to) = step.split_once('>').unwrap();
            assert_eq!(from, last, "{steps}");
            assert!(from == "-" || arrows.contains(&(from, to)), "{steps}");
            last = to;
        }
        assert_eq!(last, model);
    });
    let reached = reached.into_inner();
    assert!(reached.len() >= 3, "{reached:?}");
    let ended = reached.iter().any(|state| FINAL.contains(&state.as_str()));
    assert!(ended, "{reached:?}");
}

// Verifies: MOV-030 (P).
#[test]
fn however_often_a_reference_is_reported_it_is_one_movement_and_one_credit() {
    let runtime = runtime();
    let (world, alice, engine, door, number) = runtime.block_on(setting());
    let reports = prop::collection::vec((0..4_u8, 1..400_i64, any::<bool>(), any::<bool>()), 1..14);
    let round = std::cell::Cell::new(0_u32);
    drawn(8, &reports, |reports| {
        round.set(round.get() + 1);
        runtime.block_on(async {
            let before = world.available(alice.wallet).await;
            // The model: the first amount of each reference counts, any other is a conflict.
            let mut first: BTreeMap<u8, i64> = BTreeMap::new();
            for (reference, units, repeat, upper) in reports {
                let known = first.get(&reference).copied();
                let units = known.filter(|_| repeat).unwrap_or(units);
                let mut name = format!("n{}x{reference}", round.get());
                if upper {
                    name = name.to_uppercase();
                }
                let said = statement(&name, "instant_in", units, &number);
                // Two connectors of the same network tell it at the same moment.
                let (one, two) = tokio::join!(
                    report(&world, &engine, &said),
                    report(&world, &engine, &said)
                );
                let fits = *first.entry(reference).or_insert(units) == units;
                assert_eq!((one.is_ok(), two.is_ok()), (fits, fits), "{one:?} {two:?}");
                if let (Ok(one), Ok(two)) = (one, two) {
                    assert_eq!(one.standing.movement_id, two.standing.movement_id);
                }
            }
            let credited = world.available(alice.wallet).await - before;
            assert_eq!(credited, first.values().sum::<i64>());
            let stored = format!(
                "SELECT count(*) FROM movement.incoming WHERE lower(network_ref) LIKE 'n{}x%'",
                round.get()
            );
            let stored = world.number(&stored);
            assert_eq!(stored, i64::try_from(first.len()).unwrap());
        });
    });
    let cases = door.cases.lock().unwrap();
    assert!(cases.iter().all(|why| *why == "conflict"), "{cases:?}");
}

// Verifies: MOV-041 (P).
#[test]
fn whenever_a_cancellation_comes_either_it_or_the_sending_wins() {
    let runtime = runtime();
    let world = runtime.block_on(World::new());
    let alice = runtime.block_on(world.person(100_000_000));
    let moments = (1..50_000_i64, 0..5_000_u64, 0..5_000_u64, any::<bool>());
    drawn(40, &moments, |(units, cancel_at, send_at, taken)| {
        runtime.block_on(async {
            let pause = |micros| tokio::time::sleep(std::time::Duration::from_micros(micros));
            let sea = &world.outside.sea;
            let before = world.available(alice.wallet).await;
            let ends = if taken { Class::Done } else { Class::Refused };
            sea.send_says.lock().unwrap().push_back(Say::Is(ends));
            let movement = waiting(&world, &alice, units).await;
            let mut context = world.context();
            let (went, stopped) = tokio::join!(
                async {
                    pause(send_at).await;
                    world.engine.resume(&mut context, i64::MAX / 2, 50).await
                },
                async {
                    pause(cancel_at).await;
                    cancel(&world, &alice, &movement).await
                }
            );
            went.unwrap();
            world.work().await;
            sea.send_says.lock().unwrap().clear();
            let of = |sent: &&(kit_ids::MovementId, [u8; 16], i64)| sent.0 == movement.movement_id;
            let left = sea.sent.lock().unwrap().iter().filter(of).count();
            let state = world.state_of(&movement);
            let total = movement.total.unwrap().minor_units();
            let spent = before - world.available(alice.wallet).await;
            match (left, taken) {
                (0, _) => {
                    assert_eq!(stopped.unwrap().state, MovementState::Cancelled);
                    assert_eq!((state.as_str(), spent), ("cancelled", 0));
                    assert_eq!(reservation(&world, &movement), "released");
                }
                (1, true) => {
                    assert!(late(&stopped), "{stopped:?}");
                    assert_eq!((state.as_str(), spent), ("completed", total));
                }
                (1, false) => {
                    assert!(late(&stopped), "{stopped:?}");
                    assert_eq!((state.as_str(), spent), ("failed", 0));
                }
                (more, _) => panic!("sent {more} times"),
            }
            assert_eq!(counted(&world).1, 0);
        });
    });
}

// Verifies: MOV-044 (P).
#[test]
fn any_parts_given_back_stay_within_what_the_receiver_got() {
    let runtime = runtime();
    let world = runtime.block_on(World::new());
    let parts = (
        1_000..20_000_i64,
        prop::collection::vec((prop::option::of(1..12_000_i64), any::<bool>()), 1..7),
    );
    drawn(8, &parts, |(units, parts)| {
        runtime.block_on(async {
            let (alice, bob) = (world.person(50_000).await, world.person(0).await);
            let paid = world.pay(&alice, bob.wallet, units).await.movement_id;
            let after = world.available(alice.wallet).await;
            // The model: what is left; the charges go back once, with the first part.
            let mut left = units;
            for (part, repeat) in parts {
                let number = world.next() + 5_000_000;
                let wanted = part.unwrap_or(left);
                let done = reverse(&world, paid, true, number, part).await;
                let fits = left > 0 && wanted <= left;
                assert_eq!(done.is_ok(), fits, "{part:?} of {left}: {done:?}");
                if fits {
                    left -= wanted;
                    let rest = done.unwrap().rest.map(kit_money::Money::minor_units);
                    assert_eq!(rest, (left > 0).then_some(left));
                    if repeat {
                        // The same decision sent again gives nothing more.
                        let again = reverse(&world, paid, true, number, part).await;
                        assert!(again.is_ok(), "{again:?}");
                    }
                }
                assert_eq!(world.available(bob.wallet).await, left);
                let charges = if left == units { 0 } else { 575 };
                let back = world.available(alice.wallet).await - after;
                assert_eq!(back, units - left + charges);
            }
            let id = uuid(paid);
            let sums = world.db.ask(&format!(
                "SELECT coalesce(max(got - given), {units}) FROM movement.given_back \
                 WHERE original_id = '{id}'"
            ));
            assert_eq!(sums.trim(), left.to_string());
        });
    });
}

// Verifies: MOV-051 (P).
#[test]
fn an_approval_of_any_other_content_pays_nothing() {
    let runtime = runtime();
    let world = runtime.block_on(World::new());
    let (alice, bob) =
        runtime.block_on(async { (world.person(1_000_000).await, world.person(0).await) });
    let changes = (
        1..50_000_i64,
        any::<prop::sample::Index>(),
        any::<u8>(),
        0..3_u8,
    );
    drawn(40, &changes, |(units, at, byte, way)| {
        runtime.block_on(async {
            let quote = world.quote(&alice, bob.wallet, units).await.unwrap();
            let (right, act) = world.seen(&quote);
            let mut text = crate::world::canonical(&quote).into_bytes();
            let place = at.index(text.len());
            match way {
                0 => text[place] = b' ' + byte % 90,
                1 => drop(text.remove(place)),
                _ => text.insert(place, b' ' + byte % 90),
            }
            let text = String::from_utf8(text).unwrap();
            let hash = world.db.ask(&format!(
                "SELECT encode(sha256(convert_to('{}', 'UTF8')), 'hex')",
                text.replace('\'', "''")
            ));
            let hash = Hash::parse(hash.trim()).unwrap();
            let before = world.available(alice.wallet).await;
            let admitted = world
                .admitted::<op::Submit>(&alice, Some((&hash, &act)), key(world.next()))
                .unwrap();
            let request = SubmitRequest {
                quote_id: quote.quote_id,
                proofs: Vec::new(),
                confirm_duplicate: true,
                note_ref: None,
            };
            let mut context = world.context();
            let answer = world.engine.submit(&mut context, &admitted, request).await;
            if hash == right {
                // The drawn letter was the one that stood there.
                assert_eq!(answer.unwrap().movement.state, MovementState::Completed);
                return;
            }
            let refused = matches!(answer, Err(Fault::Refused(MovementError::ApprovalInvalid)));
            assert!(refused, "{answer:?}");
            assert_eq!(world.available(alice.wallet).await, before);
            // The quote is still good for its own person and its own content.
            let paid = world.submit(&alice, &quote, key(world.next()), true).await;
            assert_eq!(paid.unwrap().state, MovementState::Completed);
        });
    });
}

// Verifies: MOV-051 (S).
// Example: MOV-051/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_for_one_payee_does_not_pay_another() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let (first, second) = (world.person(0).await, world.person(0).await);
    let approved = world.quote(&alice, first.wallet, 10_000).await.unwrap();
    let other = world.quote(&alice, second.wallet, 10_000).await.unwrap();
    let (hash, act) = world.seen(&approved);
    let admitted = world
        .admitted::<op::Submit>(&alice, Some((&hash, &act)), key(world.next()))
        .unwrap();
    let request = SubmitRequest {
        quote_id: other.quote_id,
        proofs: Vec::new(),
        confirm_duplicate: true,
        note_ref: None,
    };
    let mut context = world.context();
    let answer = world.engine.submit(&mut context, &admitted, request).await;
    let Err(Fault::Refused(error)) = answer else {
        panic!("{answer:?}");
    };
    let told = kit_contract::registry::code(&error);
    assert_eq!(told.to_string(), "WLT-1114");
    assert_eq!(world.count("movement.movement"), "0");
    assert_eq!(world.available(alice.wallet).await, 100_000);
}
