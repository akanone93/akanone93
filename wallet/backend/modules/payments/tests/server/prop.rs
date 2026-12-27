// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Generated orders of payments, events and jobs against small models.

use std::collections::{BTreeMap, BTreeSet};

use kit_contract::Caller;
use payments::{MovementNews, PrepareMerchantRequest, RunSent, op};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use serde_json::json;

use crate::world::World;
use crate::{auto, bills, debits, paying, saved, shops};

const ACCOUNT: &str = "12345678";
const WALLET: &str = "wal_01m8qedc00e008000000000001";

/// Runs the check with this many generated values, the same ones each time.
fn each<S: Strategy>(cases: u32, values: &S, check: impl AsyncFn(S::Value)) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let config = Config {
        cases,
        failure_persistence: None,
        ..Config::default()
    };
    let mut runner =
        TestRunner::new_with_rng(config, TestRng::deterministic_rng(RngAlgorithm::ChaCha));
    let done = runner.run(values, |value| {
        runtime.block_on(check(value));
        Ok(())
    });
    done.unwrap();
}

// Verifies: PMT-022, PMT-025.
#[test]
fn any_order_of_payers_and_events_pays_a_bill_at_most_once() {
    let steps = prop::collection::vec(0..6_u8, 1..11);
    each(6, &steps, async |steps| {
        let (world, biller) = bills::world().await;
        let mine = paying::looked(&world, &biller, ACCOUNT, 500).await;
        let theirs = paying::looked_by_another(&world, &biller, ACCOUNT).await;
        let (mut held, mut ended, mut paid) = (None, Vec::new(), 0);
        for (n, step) in (1..).zip(steps) {
            match step {
                0 | 1 => {
                    let (who, lookup) = if step == 0 {
                        (world.call::<op::PrepareBill>(Caller::Customer), &mine)
                    } else {
                        (world.other::<op::PrepareBill>(), &theirs)
                    };
                    let request = paying::wanted(lookup, None, WALLET);
                    if let Ok(done) = paying::send(&world, &who, request).await {
                        assert!(held.is_none() && paid == 0, "a second payment");
                        held = Some((done, n));
                    } else {
                        assert!(held.is_some() || paid > 0, "a free bill was refused");
                    }
                }
                2..=4 => {
                    let news = [
                        MovementNews::Started,
                        MovementNews::Completed,
                        MovementNews::Failed,
                    ][usize::from(step) - 2];
                    let Some((done, number)) = held.take() else {
                        continue;
                    };
                    let event = paying::seen(&done, number, 500, news);
                    // Told twice, counted once.
                    paying::told(&world, event.clone()).await;
                    paying::told(&world, event.clone()).await;
                    match news {
                        MovementNews::Started => held = Some((done, number)),
                        MovementNews::Completed => {
                            paid += 1;
                            ended.push(event);
                        }
                        _ => ended.push(event),
                    }
                }
                // An event of an earlier payment arrives late.
                _ => {
                    if let Some(event) = ended.first() {
                        paying::told(&world, event.clone()).await;
                    }
                }
            }
        }
        let open = world.db.ask(
            "SELECT count(*) FILTER (WHERE state IN ('prepared', 'submitted')) || ' ' \
             || count(*) FILTER (WHERE state NOT IN ('prepared', 'submitted', 'failed', \
             'cancelled', 'expired')) FROM payment.purchase",
        );
        assert_eq!(open, format!("{} {paid}", u8::from(held.is_some())));
        assert!(paid <= 1);
    });
}

// Verifies: PMT-040.
#[test]
fn any_mix_of_saving_and_removing_keeps_one_entry_for_a_reference() {
    let steps = prop::collection::vec((0..3_usize, any::<bool>()), 1..10);
    each(5, &steps, async |steps| {
        let (world, biller) = bills::world().await;
        let accounts = ["12345678", "12345679", "87654321"];
        let mut model: BTreeMap<usize, String> = BTreeMap::new();
        for (which, removes) in steps {
            if removes {
                if let Some(id) = model.remove(&which) {
                    assert!(saved::remove_saved(&world, false, &id).await);
                }
                continue;
            }
            let entry = saved::save(&world, &biller, accounts[which]).await.saved;
            let id = entry.saved_id.to_string();
            assert_eq!(*model.entry(which).or_insert_with(|| id.clone()), id);
        }
        let stored = world
            .db
            .ask("SELECT count(*) FROM payment.saved_biller WHERE NOT removed");
        assert_eq!(stored, model.len().to_string());
    });
}

// Verifies: PMT-045.
#[test]
fn any_times_jobs_and_lost_answers_send_a_bill_with_one_key() {
    let tick = (2..7_u8, 300..1_300_u32, 0..4_u8, any::<bool>());
    let steps = prop::collection::vec(tick, 1..9);
    each(6, &steps, async |steps| {
        let (world, _, _) = auto::set_up().await;
        for (day, minute, says, both) in steps {
            auto::at(&world, &format!("2026-12-0{day}"), minute);
            world.stub.set(|s| {
                s.sending = (says == 0).then_some(RunSent::Unknown);
            });
            let (mut one, mut two) = (world.context(), world.context());
            drop(world.module.notice_bills(&mut one, 10).await);
            if both {
                let done = tokio::join!(
                    world.module.run_auto_pays(&mut one, 10),
                    world.module.run_auto_pays(&mut two, 10)
                );
                drop(done);
            } else {
                drop(world.module.run_auto_pays(&mut one, 10).await);
            }
            if says == 3 {
                auto::movement_says(&world, MovementNews::Completed);
            }
        }
        // Nothing has failed, so every sending of the bill is the same one.
        let keys = world.stub.set(|s| s.sends.clone());
        assert!(keys.iter().all(|key| *key == keys[0]), "{keys:?}");
        let runs = world.db.ask("SELECT count(*) FROM payment.auto_run");
        assert!(["0", "1"].contains(&runs.as_str()), "{runs}");
    });
}

// Verifies: PMT-065.
#[test]
fn any_customers_and_amounts_pay_a_single_use_code_once() {
    let steps = prop::collection::vec((any::<bool>(), prop::option::of(7_498..7_503_i64)), 1..8);
    each(6, &steps, async |steps| {
        let world = World::new().await;
        shops::leads(&world, "once", shops::shop(true, Some(7_500)));
        let mut held = false;
        for (other, amount) in steps {
            let who = if other {
                world.other::<op::PrepareMerchant>()
            } else {
                world.call::<op::PrepareMerchant>(Caller::Customer)
            };
            let more = amount.map_or_else(
                || json!({}),
                |a| json!({"amount": {"currencyCode": "ETB", "minorUnits": a.to_string()}}),
            );
            let request: PrepareMerchantRequest = shops::asked("once", &more);
            let right = amount.is_none_or(|a| a == 7_500);
            let done = shops::send(&world, &who, request).await;
            assert_eq!(done.is_ok(), right && !held, "{:?}", done.err());
            held |= right;
        }
        let stored = world.db.ask("SELECT count(*) FROM payment.purchase");
        assert_eq!(stored, u8::from(held).to_string());
    });
}

// Verifies: PMT-081.
#[test]
fn any_debits_of_a_payee_stay_within_the_confirmed_mandate() {
    // Reference, amount around the limit of 5,000, and whether the answer to it is lost.
    let steps = prop::collection::vec((0..5_u8, 4_990..5_010_i64, any::<bool>()), 1..9);
    each(6, &steps, async |steps| {
        let world = World::new().await;
        debits::announce(
            &world,
            debits::said("z", "p1", "Payee", 9_999, "2026-12-01"),
        )
        .await;
        debits::confirm(&world, "Payee", 1).await;
        let mut first: BTreeMap<u8, i64> = BTreeMap::new();
        for (reference, amount, lost) in steps {
            let debit = debits::said(&reference.to_string(), "p1", "Payee", amount, "2026-12-01");
            let mut ctx = world.context();
            let taken = world.module.announce_debit(&mut ctx, &debit).await;
            let known = first.get(&reference).copied();
            match known {
                None => {
                    assert!(taken.unwrap());
                    first.insert(reference, amount);
                }
                // The same facts change nothing; other facts are refused.
                Some(stored) if stored == amount => assert!(!taken.unwrap()),
                Some(_) => assert!(taken.is_err()),
            }
            world.stub.set(|s| s.debit_lost = u32::from(lost));
            debits::run(&world).await;
        }
        debits::run(&world).await;
        debits::run(&world).await;
        let within = first.values().any(|amount| *amount <= 5_000);
        let done = world.db.ask(
            "SELECT count(*) || ' ' || coalesce(max(amount), 0) FROM payment.debit \
             WHERE state = 'executed'",
        );
        let (count, most) = done.split_once(' ').unwrap();
        // One in a month, never above the limit.
        assert_eq!(count, u8::from(within).to_string());
        assert!(most.parse::<i64>().unwrap() <= 5_000);
        let sent = world.stub.set(|s| s.debits.clone());
        let sent: BTreeSet<_> = sent.iter().map(|one| format!("{one:?}")).collect();
        assert!(sent.len() <= 1, "{sent:?}");
    });
}

// Verifies: PMT-084.
#[test]
fn a_debit_comes_back_once_within_its_period_whoever_asks_first() {
    // Days left of the period, and who asks in which order: the customer or the network.
    let steps = (-3..4_i64, prop::collection::vec(any::<bool>(), 1..6));
    each(12, &steps, async |(left, asks)| {
        let world = World::new().await;
        debits::announce(&world, debits::said("a", "p1", "Club", 4_000, "2026-12-01")).await;
        debits::confirm(&world, "Club", 1).await;
        debits::run(&world).await;
        world.age(
            "payment.debit",
            &format!("UPDATE payment.debit SET reclaim_until = date '2026-12-01' + {left}"),
        );
        let debit = debits::list(&world).await["debits"][0]["debitId"].clone();
        let mut first = None;
        for customer in asks {
            if customer {
                let done = debits::reclaim(&world, &debit).await;
                let may = first == Some(true) || (first.is_none() && left >= 0);
                assert_eq!(done.is_ok(), may, "{left} {done:?}");
                if may {
                    first = Some(true);
                }
            } else {
                let mut ctx = world.context();
                let taken = world.module.debit_given_back(&mut ctx, "a").await.unwrap();
                assert_eq!(taken, first.is_none());
                first.get_or_insert(false);
            }
        }
        let returns = world.stub.set(|s| s.returns.clone());
        assert_eq!(returns.is_empty(), first != Some(true));
        assert!(returns.iter().all(|key| *key == returns[0]));
    });
}
