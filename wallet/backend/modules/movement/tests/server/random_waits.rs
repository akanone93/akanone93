// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Random sequences of what waits for somebody else: services, claims and mandates.

use std::collections::BTreeSet;
use std::time::Duration;

use kit_contract::Module;
use kit_ids::Instant;
use movement::{MovementResult, MovementState};
use proptest::prelude::*;

use crate::cancel::cancel;
use crate::mandates::{end, mandate, not_valid, pay, quote};
use crate::random::{drawn, runtime};
use crate::services::shop;
use crate::world::World;

/// What happens to a payment that waits for its service.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// The person wants it back.
    Cancel,
    /// The module has given this much; `true` if nothing more follows.
    Given(i64, bool),
    /// The module is certain that it gives nothing, or nothing of this much.
    NotGiven(i64),
}

fn acts() -> impl Strategy<Value = Vec<Act>> {
    let act = prop_oneof![
        2 => Just(Act::Cancel),
        5 => (0..9_000_i64, any::<bool>()).prop_map(|(units, last)| Act::Given(units, last)),
        1 => (1..9_000_i64).prop_map(Act::NotGiven),
        // Of all that is left.
        1 => Just(Act::NotGiven(0)),
    ];
    prop::collection::vec(act, 1..7)
}

// Verifies: MOV-101, MOV-107 (P).
#[test]
fn what_is_booked_is_what_the_module_gave_and_a_cancellation_alone_moves_nothing() {
    use MovementResult::{Captured, Released};
    let runtime = runtime();
    let shop = runtime.block_on(shop());
    let world = &shop.world;
    let alice = runtime.block_on(world.person(100_000_000));
    drawn(16, &(1_000..20_000_i64, acts()), |(units, acts)| {
        runtime.block_on(async {
            let before = world.available(alice.wallet).await;
            let waits = shop.reserved(&alice, units).await;
            let total = waits.total.unwrap().minor_units();
            // The model: what was given, and whether the module may still say something.
            let (mut given, mut open) = (0, true);
            for act in acts {
                let left = units - given;
                match act {
                    Act::Cancel => {
                        let free = world.available(alice.wallet).await;
                        drop(cancel(world, &alice, &waits).await);
                        assert_eq!(world.available(alice.wallet).await, free);
                    }
                    Act::Given(part, last) => {
                        let fits = open && part > 0 && part <= left;
                        let done = shop.report(&waits, Captured, part, last).await;
                        assert_eq!(done.is_ok(), fits, "{part} of {left}: {done:?}");
                        if fits {
                            given += part;
                            open = !last && given < units;
                        }
                    }
                    Act::NotGiven(part) => {
                        let part = if part == 0 { left } else { part };
                        let fits = open && part == left;
                        let done = shop.report(&waits, Released, part, true).await;
                        assert_eq!(done.is_ok(), fits, "{part} of {left}: {done:?}");
                        open &= !fits;
                    }
                }
                world.work().await;
                assert_eq!(shop.credited(&waits, "2420"), given);
            }
            let wanted = match (open, given) {
                (true, _) => "authorised",
                (false, 0) => "cancelled",
                (false, _) => "completed",
            };
            assert_eq!(world.state_of(&waits), wanted);
            let (captured, released, _) = shop.held(&waits);
            let charges = shop.credited(&waits, "4000") + shop.credited(&waits, "2500.service");
            assert_eq!(captured, given + charges);
            // The charges go with the part that was given, never more.
            let most = (total - units) * given / units;
            assert!(charges <= most && charges >= most - 2, "{charges} {most}");
            let spent = before - world.available(alice.wallet).await;
            if open {
                assert_eq!((spent, released), (total, 0));
            } else {
                assert_eq!((spent, captured + released), (captured, total));
            }
        });
    });
}

// Verifies: MOV-102 (P).
#[test]
fn of_claim_cancellation_and_end_at_any_moment_exactly_one_takes_effect() {
    let runtime = runtime();
    let sent = runtime.block_on(crate::claims::sent());
    let world = &sent.world;
    let bob = runtime.block_on(sent.claimant());
    // Each claim ends a minute after the one before, so that the end of one leaves the others.
    let waits = runtime.block_on(async {
        let mut waits = Vec::new();
        for minute in 0..24 {
            world.at(&format!("2026-03-10T09:{minute:02}:00.000Z"));
            waits.push(sent.waits(1_000 + minute).await);
        }
        world.at("2026-03-17T08:59:00.000Z");
        world.turn_day("2026-03-17").await;
        waits
    });
    let next = std::cell::Cell::new(0_usize);
    let moments = (0..6_000_u64, 0..6_000_u64, 0..6_000_u64, any::<bool>());
    let ways = std::cell::RefCell::new(BTreeSet::new());
    drawn(24, &moments, |(claim_at, cancel_at, end_at, cancels)| {
        let nth = next.get();
        next.set(nth + 1);
        let of = &waits[nth];
        let units = of.amount.minor_units();
        let minute = |second| {
            let base = Instant::parse("2026-03-17T09:00:00.000Z").unwrap();
            let ms = base.unix_millis() + i64::try_from(nth).unwrap() * 60_000 + second;
            Instant::from_unix_millis(ms).unwrap()
        };
        runtime.block_on(async {
            let pause = |micros| tokio::time::sleep(Duration::from_micros(micros));
            let (payer, claimant) = (
                world.available(sent.alice.wallet).await,
                world.available(bob.wallet).await,
            );
            world.clock.set(minute(-1));
            let (taken, stopped, ()) = tokio::join!(
                async {
                    pause(claim_at).await;
                    sent.take(&bob, of, units).await
                },
                async {
                    pause(cancel_at).await;
                    if cancels {
                        Some(sent.cancel(of).await)
                    } else {
                        None
                    }
                },
                async {
                    pause(end_at).await;
                    world.clock.set(minute(0));
                    world.work().await;
                }
            );
            world.work().await;
            let state = world.state_of(of);
            let back = world.available(sent.alice.wallet).await - payer;
            let got = world.available(bob.wallet).await - claimant;
            let total = of.total.unwrap().minor_units();
            assert_eq!(taken.is_ok(), state == "completed", "{state}: {taken:?}");
            let cancelled = stopped.is_some_and(|answer| answer.is_ok());
            assert_eq!(cancelled, state == "cancelled", "{state}");
            let wanted = if state == "completed" {
                (0, units)
            } else {
                (total, 0)
            };
            assert_eq!((back, got), wanted, "{state}");
            assert_eq!(sent.journals(of), 2, "{state}");
            ways.borrow_mut().insert(state);
        });
    });
    assert!(ways.borrow().len() >= 2, "{ways:?}");
}

// Verifies: MOV-057 (P).
#[test]
fn a_mandate_pays_exactly_what_the_model_allows_and_nothing_after_its_end() {
    let runtime = runtime();
    let world = runtime.block_on(World::new());
    let week = std::cell::Cell::new(0_i64);
    let step = (0..2_i64, 1..5_u32, 1..2_600_i64, 0..6_u8);
    drawn(8, &prop::collection::vec(step, 2..8), |steps| {
        runtime.block_on(async {
            world.at("2026-03-10T09:00:00.000Z");
            let (alice, bob) = (world.person(100_000).await, world.person(0).await);
            let id = mandate(&world, &alice, &bob, 2_000).await;
            let mut paid = 0;
            // The model: ended or not, the executions used and the week of the last one.
            let (mut ended, mut used, mut last) = (false, BTreeSet::new(), None);
            for (later, execution, units, ends) in steps {
                week.set(week.get() + later);
                let day = format!("SELECT date '2026-03-17' + 7 * {}", week.get());
                let day = world.db.ask(&day).trim().to_owned();
                world.turn_day(&day).await;
                world.at(&format!("{day}T09:00:00.000Z"));
                let asked = quote(&world, (id, execution), (&alice, &bob), units).await;
                if ended || units > 2_000 {
                    assert!(not_valid(&asked), "{asked:?}");
                    continue;
                }
                let asked = asked.unwrap();
                // Sometimes it ends between the quote and the execution, or at the same time.
                let free = !used.contains(&execution) && last != Some(week.get());
                let done = if ends == 1 {
                    let (stopped, done) = tokio::join!(
                        end(&world, Module::Transfers, id),
                        pay(&world, (id, execution), &asked)
                    );
                    stopped.unwrap();
                    ended = true;
                    done
                } else {
                    if ends == 0 {
                        end(&world, Module::Transfers, id).await.unwrap();
                        ended = true;
                    }
                    pay(&world, (id, execution), &asked).await
                };
                let went = done.is_ok_and(|done| done.state == MovementState::Completed);
                match ends {
                    // At the same moment either order is right, but nothing that does not fit.
                    1 => assert!(free || !went),
                    _ => assert_eq!(went, free && !ended, "{execution} {used:?}"),
                }
                if went {
                    used.insert(execution);
                    last = Some(week.get());
                    paid += units;
                }
                assert_eq!(world.available(bob.wallet).await, paid);
            }
            assert!(end(&world, Module::Transfers, id).await.is_ok());
        });
        week.set(week.get() + 1);
    });
    world.consistent();
}
