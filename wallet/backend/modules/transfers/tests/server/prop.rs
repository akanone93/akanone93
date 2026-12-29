// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Generated orders of events and generated dates against small models.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "a test may stop at a broken answer"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use kit_contract::Wire;
use kit_ids::QuoteId;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use serde_json::{Value, json};
use transfers::*;

use crate::engine::Answers;
use crate::requests::{answer, asking, by, create, in_tx, moved};
use crate::world::*;
use crate::{abroad, claims, recalls, requests, schedules};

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

/// Days since 1970-01-01, and back.
fn number_of(year: i64, month: i64, day: i64) -> i64 {
    (1970..year)
        .map(|y| if leap(y) { 366 } else { 365 })
        .sum::<i64>()
        + (1..month).map(|m| days_in(year, m)).sum::<i64>()
        + day
        - 1
}

fn date_of(mut number: i64) -> String {
    let (mut year, mut month) = (1970, 1);
    while number >= if leap(year) { 366 } else { 365 } {
        number -= if leap(year) { 366 } else { 365 };
        year += 1;
    }
    while number >= days_in(year, month) {
        number -= days_in(year, month);
        month += 1;
    }
    format!("{year:04}-{month:02}-{:02}", number + 1)
}

const fn leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

const fn days_in(year: i64, month: i64) -> i64 {
    match month {
        2 if leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The run of this number as the text of TRF-041 and TRF-042 says it.
fn wanted(frequency: &str, start: (i64, i64, i64), day: i64, n: i64) -> String {
    let (year, month, first) = start;
    let begin = number_of(year, month, first);
    match frequency {
        "daily" => date_of(begin + n - 1),
        "weekly" => date_of(begin + 7 * (n - 1)),
        "yearly" => {
            let year = year + n - 1;
            date_of(number_of(year, month, first.min(days_in(year, month))))
        }
        _ => {
            let on = |k: i64| {
                let months = year * 12 + month - 1 + k;
                let (y, m) = (months / 12, months % 12 + 1);
                number_of(y, m, day.min(days_in(y, m)))
            };
            let skip = i64::from(on(0) < begin);
            date_of(on(n - 1 + skip))
        }
    }
}

// Verifies: TRF-041, TRF-042.
#[tokio::test]
async fn run_dates_are_those_of_a_calendar() {
    let world = World::new().await;
    let one = (
        0..4_usize,
        2024..2050_i64,
        1..13_i64,
        1..32_i64,
        1..32_i64,
        1..60_i64,
    );
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let (mut asked, mut model) = (String::new(), Vec::new());
    for i in 0..600 {
        let (kind, year, month, first, day, n) = one.new_tree(&mut runner).unwrap().current();
        let frequency = ["daily", "weekly", "monthly", "yearly"][kind];
        let first = first.min(days_in(year, month));
        let start = date_of(number_of(year, month, first));
        let comma = if i == 0 { "" } else { "," };
        write!(asked, "{comma}({i},'{frequency}',date '{start}',{day},{n})").unwrap();
        model.push(wanted(frequency, (year, month, first), day, n));
    }
    let found = world.db.ask(&format!(
        "SELECT string_agg(transfer.occurrence(f, s, d, n)::text, ',' ORDER BY i) \
         FROM (VALUES {asked}) AS v (i, f, s, d, n)"
    ));
    assert_eq!(found.split(',').collect::<Vec<_>>(), model);
}

// Verifies: TRF-043.
#[tokio::test]
async fn a_run_moves_to_the_nearest_open_day_on_its_side() {
    let world = World::new().await;
    let one = (
        0..3_usize,
        number_of(2026, 1, 1)..number_of(2028, 1, 1),
        prop::collection::btree_set(-12..13_i64, 0..18),
    );
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let (mut asked, mut model) = (String::new(), Vec::new());
    for i in 0..300 {
        let (rule, due, closed) = one.new_tree(&mut runner).unwrap().current();
        let step = [0, -1, 1][rule];
        let mut day = 0;
        while step != 0 && closed.contains(&day) {
            day += step;
        }
        model.push(date_of(due + day));
        let closed: Vec<_> = closed.iter().map(|k| date_of(due + k)).collect();
        let comma = if i == 0 { "" } else { "," };
        let rule = ["same_day", "before", "after"][rule];
        let (due, closed) = (date_of(due), closed.join(","));
        write!(
            asked,
            "{comma}({i},date '{due}','{rule}','{{{closed}}}'::date[])"
        )
        .unwrap();
    }
    let found = world.db.ask(&format!(
        "SELECT string_agg(transfer.moved(d, r, c)::text, ',' ORDER BY i) \
         FROM (VALUES {asked}) AS v (i, d, r, c)"
    ));
    assert_eq!(found.split(',').collect::<Vec<_>>(), model);
}

// Verifies: TRF-002.
#[test]
fn any_mix_of_adds_and_removals_keeps_one_payee_for_each_target() {
    let steps = prop::collection::vec((0..2_usize, any::<bool>()), 1..9);
    each(5, &steps, async |steps| {
        let world = World::new().await;
        let targets = ["100000000002", "100000000006"];
        let mut model: BTreeMap<usize, String> = BTreeMap::new();
        for (key, (target, removes)) in (1..).zip(steps) {
            if removes {
                if let Some(id) = model.remove(&target) {
                    let body = json!({ "payeeId": id });
                    in_tx!(world, remove_payee, RemovePayee, false, key, body).unwrap();
                }
                continue;
            }
            let body = json!({"receiver": {"walletNumber": targets[target]}});
            let id = world.add(key, body).await.unwrap().payee.id.to_string();
            let known = model.entry(target).or_insert_with(|| id.clone());
            assert_eq!(*known, id);
        }
        let open = world
            .db
            .ask("SELECT count(*) FROM transfer.payee WHERE state <> 'removed'");
        assert_eq!(open, model.len().to_string());
    });
}

// Verifies: TRF-062.
#[test]
fn any_order_of_payments_pays_a_request_at_most_once() {
    let steps = prop::collection::vec(0..5_u32, 1..10);
    each(6, &steps, async |steps| {
        let world = requests::world().await;
        let id = create(&world, 1, asking(2, 8_000)).await.unwrap();
        // The quote that holds the request, and whether its money has moved.
        let (mut held, mut paid): (Option<(QuoteId, u32)>, u32) = (None, 0);
        let mut ended = Vec::new();
        for (key, step) in (2..).zip(steps) {
            match (step, held) {
                (0 | 1, _) => match answer(&world, key, &id, "PAY").await {
                    Ok(done) => {
                        assert!(held.is_none() && paid == 0, "a second quote");
                        held = done.quote.map(|q| (q.quote_id, key));
                    }
                    Err(code) if paid > 0 => assert_eq!(code, "WLT-1830"),
                    Err(code) => assert!(held.is_some() && code == "WLT-1831", "{code}"),
                },
                (2, Some((quote, n))) => {
                    moved(&world, quote, n, "completed").await;
                    ended.push((quote, n, "completed"));
                    (held, paid) = (None, paid + 1);
                }
                (3, Some((quote, n))) => {
                    moved(&world, quote, n, "failed").await;
                    ended.push((quote, n, "failed"));
                    held = None;
                }
                // An event of an earlier payment that is told once more.
                _ => {
                    if let Some((quote, n, what)) = ended.last() {
                        moved(&world, *quote, *n, what).await;
                    }
                }
            }
        }
        assert!(paid <= 1);
        let state = world.db.ask("SELECT state FROM transfer.money_request");
        assert_eq!(state == "paid", paid == 1, "{state}");
    });
}

// Verifies: TRF-070.
#[test]
fn any_parts_sent_back_never_exceed_what_came() {
    let steps = prop::collection::vec((0..4_u32, 1..9_000_i64), 1..10);
    each(6, &steps, async |steps| {
        let world = recalls::paid().await;
        let (mut rest, mut open) = (8_000_i64, Vec::new());
        for (key, (step, amount)) in (3..).zip(steps) {
            match step {
                0 | 1 => match recalls::send_back(&world, key, amount).await {
                    Ok(quote) => {
                        assert!(amount <= rest, "{amount} of {rest}");
                        rest -= amount;
                        open.push((quote, key, amount));
                    }
                    Err(code) => {
                        assert_eq!(code, "WLT-1840");
                        assert!(amount > rest, "{amount} of {rest}");
                    }
                },
                _ => {
                    let Some((quote, n, amount)) = open.pop() else {
                        continue;
                    };
                    let what = if step == 2 { "completed" } else { "failed" };
                    // Told twice, counted once.
                    moved(&world, quote, n, what).await;
                    moved(&world, quote, n, what).await;
                    if step == 3 {
                        rest += amount;
                    }
                }
            }
        }
        let held = world.db.ask(
            "SELECT coalesce(sum(p.amount), 0) FROM transfer.money_back b \
             JOIN transfer.prepared p USING (quote_id) WHERE NOT b.released",
        );
        assert_eq!(held, (8_000 - rest).to_string());
    });
}

// Verifies: TRF-026.
#[test]
fn the_first_end_of_a_claim_is_its_only_one() {
    let steps = prop::collection::vec(0..3_usize, 1..6);
    each(8, &steps, async |steps| {
        let world = World::new().await;
        let quote = claims::sent(&world, 1, 1).await;
        claims::joins(&world);
        let module = &world.module;
        for step in &steps {
            let mut context = world.context();
            let movement = claims::movement(1);
            // A later end is refused or does nothing.
            let told = match step {
                0 => {
                    module
                        .movement_completed(&mut context, quote, movement)
                        .await
                }
                1 => module.movement_expired(&mut context, quote, movement).await,
                _ => module.movement_failed(&mut context, quote, movement).await,
            };
            drop(told);
            let first = ["claimed", "returned", "cancelled"][steps[0]];
            assert_eq!(claims::state(&world, 1), first);
        }
        assert_eq!(claims::claim(&world, 1, NEWCOMER).await, "WLT-1807");
        assert_eq!(world.count("completed"), u32::from(steps[0] == 0));
    });
}

// Verifies: TRF-035.
#[test]
fn reports_of_a_partner_in_any_order_credit_a_return_once() {
    let steps = prop::collection::vec((any::<bool>(), 0..2_i64), 1..7);
    each(6, &steps, async |steps| {
        let world = World::new().await;
        world.around.state().rules.return_at_original_rate = true;
        let (_, got) = abroad::sent(&world).await;
        world.around.state().returns = Returns::Sent;
        let mut end = None;
        for (returned, less) in steps {
            let status = if returned {
                RemitStatus::Returned
            } else {
                RemitStatus::PaidOut
            };
            let amount = kit_money::Money::new(got.currency(), got.minor_units() - less);
            abroad::told(&world, abroad::report(status, amount)).await;
            if less == 0 {
                end.get_or_insert(returned);
            }
            let state = world.db.ask("SELECT state FROM transfer.remittance");
            let wanted = match end {
                Some(true) => "returned",
                Some(false) => "paid_out",
                None => "sent",
            };
            assert_eq!(state, wanted);
        }
        let credited = world
            .db
            .ask("SELECT count(*) || ' ' || coalesce(sum(amount), 0) FROM transfer.remit_return");
        let wanted = if end == Some(true) { "1 50000" } else { "0 0" };
        assert_eq!(credited, wanted);
    });
}

// Verifies: TRF-044, TRF-045.
#[test]
fn any_times_losses_and_jobs_pay_a_due_date_once() {
    let tick = (1..5_u32, 0..1_440_u32, 0..4_u32, any::<bool>());
    let steps = prop::collection::vec(tick, 1..9);
    each(6, &steps, async |steps| {
        let world = schedules::world().await;
        schedules::made(&world, 1, schedules::daily()).await;
        let mut reached = BTreeSet::new();
        for (day, minute, trouble, both) in steps {
            schedules::at(&world, &format!("2026-12-0{day}"), minute);
            let answers = match trouble {
                0 => Answers::Lost,
                1 => Answers::Silent,
                _ => Answers::Completes,
            };
            schedules::answers(&world, answers);
            // Six in the morning is the time of the runs.
            if minute >= 360 {
                reached.insert(day);
            }
            let (mut one, mut two) = (world.context(), world.context());
            if both {
                let done = tokio::join!(
                    world.module.run_schedules(&mut one, 50),
                    world.module.run_schedules(&mut two, 50)
                );
                drop(done);
            } else {
                drop(world.module.run_schedules(&mut one, 50).await);
            }
            schedules::expire_claims(&world);
        }
        assert!(schedules::movements(&world) <= reached.len());
        let runs = world.db.ask(
            "SELECT count(*) || ' ' || count(DISTINCT due_date) || ' ' \
             || count(*) FILTER (WHERE state = 'done') FROM transfer.schedule_run",
        );
        let runs: Vec<usize> = runs.split(' ').map(|n| n.parse().unwrap()).collect();
        assert_eq!(runs[0], runs[1], "one run for a due date");
        assert!(runs[2] <= schedules::movements(&world));
        assert!(schedules::movements(&world) <= runs[0]);
    });
}

// Verifies: TRF-066.
#[test]
fn reports_of_the_network_in_any_number_make_one_request_each() {
    let steps = prop::collection::vec((0..3_usize, 1..900_i64), 1..9);
    each(5, &steps, async |steps| {
        let world = requests::world().await;
        let mut first: BTreeMap<usize, i64> = BTreeMap::new();
        for (reference, amount) in steps {
            let asked = NetworkRequest {
                reference: format!("net-{reference}"),
                payer_phone: phone(0),
                account: BankAccount {
                    bank_code: "BANKA".to_owned(),
                    number: "100200305".to_owned(),
                },
                amount: birr(amount),
                note: None,
            };
            let mut context = world.context();
            drop(world.module.network_request(&mut context, &asked).await);
            first.entry(reference).or_insert(amount);
        }
        let stored = world.db.ask(
            "SELECT string_agg(amount::text, ',' ORDER BY network_request_ref) \
             FROM transfer.money_request",
        );
        let model: Vec<_> = first.values().map(i64::to_string).collect();
        assert_eq!(stored, model.join(","));
    });
}
