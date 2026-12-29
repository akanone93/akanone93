// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The comparison, its booking and its decisions under crashes, other orders of arrival, hostile
//! statements and direct access to the tables.

use kit_contract::{Caller, Code};
use settlement::*;

use crate::far::{BANK, DAY, crossing, entry, statement};
use crate::world::{World, admitted, refused_by};

/// Everything that a day needs, each part as often as it is called.
async fn flow(world: &World, key: u32) {
    let mut context = world.context();
    let _day = world.module.compare(&mut context, BANK, DAY).await;
    let run = world.ask("SELECT id FROM settlement.run WHERE state = 'finished'");
    if !run.is_empty() {
        let request = PayCounterpartyRequest {
            purpose: SettlementPaymentPurpose::BookingOfTheDay,
            counterparty: None,
            amount: None,
            account_id: None,
            destination_id: None,
            run_id: Some(run.parse().unwrap()),
            reason_code: Code::parse("statement").unwrap(),
        };
        let staff = admitted::<op::PayCounterparty>(Caller::Staff, key);
        let _booked = world
            .module
            .pay_counterparty(&mut context, &staff, request)
            .await;
    }
    let open = "SELECT id FROM settlement.exception WHERE kind = 'unknown_credit' \
                AND state = 'open'";
    let open = world.ask(open);
    if !open.is_empty() {
        let request = serde_json::json!({"exceptionId": open, "resolution": "network_settlement",
            "evidence": ["FT1"], "reasonCode": "checked"});
        let request: ResolveExceptionRequest = kit_contract::Wire::accept(request).unwrap();
        let staff = admitted::<op::ResolveException>(Caller::Staff, key);
        let _ended = world
            .module
            .resolve_exception(&mut context, &staff, request)
            .await;
    }
    let _item = world.module.item_due(&mut context, "drm_1").await;
    let _rest = world.module.tend(&mut context).await;
}

fn day(world: &World) {
    let far = &mut world.parts.state().far;
    let mut late = crossing("LATE", -400);
    late.completed = None;
    let lines = vec![
        entry(1, "A", 5000),
        entry(2, "B", -900),
        entry(3, "", 777),
        entry(4, "LATE", -400),
        entry(5, "A", 5000),
    ];
    far.statements = vec![statement(1_000_000, lines)];
    far.crossings = vec![
        crossing("A", 5000),
        crossing("B", -1000),
        late,
        crossing("C", -60),
    ];
    far.part = 2;
    far.item = Some(Item {
        amount: 33,
        currency: "ETB".to_owned(),
    });
}

const RESULT: &str = "SELECT concat_ws(E'\\n', \
     (SELECT string_agg(concat_ws(' ', position, result, match_row IS NOT NULL), ',' \
        ORDER BY position) FROM settlement.statement_line), \
     (SELECT string_agg(concat_ws(' ', kind, state, amount, resolution), ',' ORDER BY kind, amount) \
        FROM settlement.exception), \
     (SELECT string_agg(concat_ws(' ', purpose, side, amount, state), ',' ORDER BY purpose, side) \
        FROM settlement.posting), \
     (SELECT string_agg(concat_ws(' ', task, done), ',' ORDER BY task) FROM settlement.errand), \
     (SELECT string_agg(concat_ws(' ', state, step, sums), ',') FROM settlement.run), \
     (SELECT count(*) FROM settlement.kit_outbox))";

async fn stopped_at(nth: u32) -> (bool, String) {
    let world = World::new().await;
    day(&world);
    let _before = world.module.stop_at(nth);
    flow(&world, 1).await;
    let stopped = world.module.stop_at(0) == 0;
    for key in 2..4 {
        flow(&world, key).await;
    }
    let far = &world.parts.state().far;
    // Each order moved money once, however often it was asked for.
    let done = world.ask("SELECT count(*) FROM settlement.posting WHERE state = 'done'");
    assert_eq!(done, far.movements.len().to_string(), "stop {nth}");
    (stopped, world.ask(RESULT))
}

async fn every_fourth(first: u32) {
    let whole = stopped_at(0).await.1;
    assert!(
        whole.contains("finished 9") && !whole.contains("signed"),
        "{whole}"
    );
    let mut nth = first;
    loop {
        let (stopped, seen) = stopped_at(nth).await;
        assert_eq!(seen, whole, "stop {nth}");
        if !stopped {
            break;
        }
        nth += 4;
        assert!(nth < 400, "the boundaries do not end");
    }
    assert!(nth > 40, "only {nth}");
}

// Verifies: STL-091 (F), STL-050 (F), STL-090 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_the_day_changes_nothing_in_its_result_1() {
    every_fourth(1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_the_day_changes_nothing_in_its_result_2() {
    every_fourth(2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_the_day_changes_nothing_in_its_result_3() {
    every_fourth(3).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_the_day_changes_nothing_in_its_result_4() {
    every_fourth(4).await;
}

/// Numbers that look random and are the same on every run.
struct Dice(u64);

impl Dice {
    fn of(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963);
        (self.0 >> 33) % sides
    }
    fn shuffle<T>(&mut self, all: &mut [T]) {
        for at in (1..all.len()).rev() {
            let other = usize::try_from(self.of(at as u64 + 1)).unwrap();
            all.swap(at, other);
        }
    }
}

fn some_day(dice: &mut Dice) -> (Vec<Entry>, Vec<Crossing>) {
    let amounts = [-500, -500, 700, 700, -500, 90];
    let amount = |dice: &mut Dice| amounts[usize::try_from(dice.of(6)).unwrap()];
    let name = |dice: &mut Dice, prefix: &str| Some(format!("{prefix}{}", dice.of(3)));
    let lines = (1..=dice.of(9)).map(|n| {
        let amount = amount(dice);
        let mut line = entry(u32::try_from(n).unwrap(), "", amount);
        match dice.of(5) {
            0 => line.request_key = name(dice, "K"),
            1 => line.movement_reference = name(dice, "R"),
            2 => line.structured_reference = name(dice, "S"),
            3 => line.external_ref = format!("P{}-{n}", dice.of(3)),
            _ => {}
        }
        line
    });
    let mut lines: Vec<Entry> = lines.collect();
    // Now and then the outside system shows a line twice.
    if let Some(mut again) = lines.first().cloned().filter(|_| dice.of(2) == 0) {
        again.position = u32::try_from(lines.len() + 1).unwrap();
        again.external_ref = format!("X-{}", again.position);
        lines.push(again);
    }
    let moved = (0..dice.of(9)).map(|_| {
        let mut one = crossing("", amount(dice));
        match dice.of(5) {
            0 => one.request_key = name(dice, "K"),
            1 => one.reference = name(dice, "R"),
            2 => one.structured_reference = name(dice, "S"),
            3 => one.part_of = name(dice, "S"),
            _ => {}
        }
        one.completed =
            [Some(true), Some(true), Some(false), None][usize::try_from(dice.of(4)).unwrap()];
        one
    });
    let moved = moved.collect();
    (lines, moved)
}

/// What every line, by its own reference, has become, and what every movement has.
async fn judged(world: &World, source: &str, lines: Vec<Entry>, moved: Vec<Crossing>) -> String {
    let (head, lines) = statement(1_000_000, lines);
    let head = Head {
        source: source.to_owned(),
        ..head
    };
    {
        let far = &mut world.parts.state().far;
        (far.statements, far.crossings) = (vec![(head, lines)], moved);
        far.day.tolerance = 20;
    }
    let mut context = world.context();
    let done = world.module.compare(&mut context, source, DAY).await;
    assert_eq!(done, Ok(()));
    let open = format!("SELECT count(*) FROM settlement.waiting_line WHERE source = '{source}'");
    assert_eq!(world.ask(&open), "0", "a line that nobody has judged");
    world.ask(&format!(
        "SELECT concat_ws(E'\\n', (SELECT string_agg(concat_ws(' ', l.external_ref, l.result, \
         m.rule, m.difference, (SELECT string_agg(c.movement_id, '+' ORDER BY c.movement_id) \
         FROM settlement.crossing c WHERE c.match_row = l.match_row)), ',' ORDER BY l.external_ref) \
         FROM settlement.statement s JOIN settlement.statement_line l ON l.statement_row = s.row_id \
         LEFT JOIN settlement.match m ON m.row_id = l.match_row WHERE s.source = '{source}'), \
         (SELECT string_agg(concat_ws(' ', e.kind, e.amount, e.movement_id), ',' ORDER BY e.kind, \
         e.amount, e.movement_id) FROM settlement.exception e WHERE e.source = '{source}'), \
         (SELECT string_agg(concat_ws(' ', movement_id, result), ',' ORDER BY movement_id) \
         FROM settlement.crossing WHERE source = '{source}'))"
    ))
}

// Verifies: STL-060 (P), STL-061 (P), STL-062 (P), STL-068 (P).
#[tokio::test(flavor = "multi_thread")]
async fn the_order_of_arrival_never_changes_a_match() {
    let world = World::new().await;
    let mut dice = Dice(20_261_201);
    let mut kinds = String::new();
    for round in 0..40 {
        let (lines, moved) = some_day(&mut dice);
        let first = judged(
            &world,
            &format!("one_{round}"),
            lines.clone(),
            moved.clone(),
        )
        .await;
        let (mut lines, mut moved) = (lines, moved);
        dice.shuffle(&mut moved);
        dice.shuffle(&mut lines);
        for (at, line) in lines.iter_mut().enumerate() {
            line.position = u32::try_from(at + 1).unwrap();
        }
        world.parts.state().far.part = 1 + round % 4;
        let second = judged(&world, &format!("two_{round}"), lines, moved).await;
        world.parts.state().far.part = 1000;
        assert_eq!(first, second, "round {round}");
        kinds.push_str(&first);
    }
    // The days were not all empty: every rule and the main kinds came up.
    let words = [
        "matched 1",
        "matched 2",
        "matched 4",
        "matched 6",
        "executed_twice",
        "missing_",
    ];
    let absent: Vec<_> = words
        .iter()
        .filter(|word| !kinds.contains(**word))
        .collect();
    assert!(absent.is_empty(), "{absent:?}");
    // The booking always reaches the statement: the function itself refuses anything else.
    let wrong = "SELECT count(*) FROM settlement.statement s WHERE s.closing - s.opening <> \
         COALESCE((SELECT sum(CASE p.side WHEN 'credit' THEN p.amount ELSE -p.amount END) \
         FROM settlement.posting p WHERE p.statement_row = s.row_id AND p.state = 'prepared'), 0)";
    assert_eq!(world.ask(wrong), "0");
}

// Verifies: STL-050 (S), STL-050 (P), STL-051 (I).
#[tokio::test]
async fn a_hostile_statement_is_not_taken() {
    let good = || statement(0, vec![entry(1, "A", 10), entry(2, "B", 20)]);
    let bad: [(&str, fn(&mut Head, &mut Vec<Entry>)); 7] = [
        ("closing", |h, _| h.closing += 1),
        ("sums", |h, _| (h.total_credit, h.closing) = (31, 31)),
        ("place", |_, e| e[1].position = 3),
        ("twice", |_, e| e[1].position = 1),
        ("amount", |_, e| e[1].amount = -20),
        ("count", |h, _| h.line_count = 1),
        ("text", |_, e| e[1].external_ref = "a\u{202e}b".to_owned()),
    ];
    for (name, change) in bad {
        let world = World::new().await;
        let (mut head, mut lines) = good();
        change(&mut head, &mut lines);
        world.parts.state().far.statements = vec![(head, lines)];
        let mut context = world.context();
        let wanted = Wanted {
            source: BANK.to_owned(),
            account_id: crate::far::ACCOUNT_1000.to_owned(),
            kind: "account_statement".to_owned(),
            business_date: DAY.to_owned(),
            file_ref: None,
        };
        let taken = world.module.take_statement(&mut context, &wanted).await;
        assert!(taken.is_err(), "{name}");
        let whole = "SELECT count(*) FROM settlement.statement WHERE complete";
        assert_eq!(world.ask(whole), "0", "{name}");
        // The true one is still taken where nothing of the false one was kept.
        if world.ask("SELECT count(*) FROM settlement.statement") == "0" {
            world.parts.state().far.statements = vec![good()];
            let taken = world.module.take_statement(&mut context, &wanted).await;
            assert_eq!(taken, Ok(()), "{name}");
            // The same number with other content is not the same statement.
            let mut other = good();
            other.0.raw_hash = "e6".repeat(32);
            world.parts.state().far.statements = vec![other];
            assert!(
                world
                    .module
                    .take_statement(&mut context, &wanted)
                    .await
                    .is_err()
            );
        }
    }
}

// Verifies: STL-036 (I), STL-046 (S), STL-051 (S), STL-064 (C), STL-082 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_tables_refuse_what_the_functions_never_do() {
    let world = World::new().await;
    day(&world);
    for key in 1..3 {
        flow(&world, key).await;
    }
    let attacks = [
        "UPDATE settlement.crossing SET state = 'failed' WHERE state = 'completed'",
        "UPDATE settlement.crossing SET amount = amount + 1, expected = expected + 1",
        "UPDATE settlement.statement SET closing = closing + 1, total_credit = total_credit + 1",
        "UPDATE settlement.statement SET complete = false, follows = false, state = 'received'",
        "UPDATE settlement.statement_line SET amount = 1",
        "UPDATE settlement.match SET difference = 9",
        "UPDATE settlement.posting SET amount = 1",
        "UPDATE settlement.posting SET state = 'signed' WHERE state = 'done'",
        "DELETE FROM settlement.posting",
        "DELETE FROM settlement.exception",
        "DELETE FROM settlement.statement_line",
        "INSERT INTO settlement.posting (name, belongs, purpose, side, amount, currency, state) \
         VALUES ('x', 'x', 'network_cost', 'debit', 1, 'ETB', 'signed')",
        "INSERT INTO settlement.posting (name, belongs, purpose, side, amount, currency, \
         first_signer, second_signer, state) \
         VALUES ('x', 'x', 'network_cost', 'debit', 1, 'ETB', 'a', 'a', 'signed')",
        "INSERT INTO settlement.posting (name, belongs, purpose, side, amount, currency, \
         first_signer, second_signer, state) \
         VALUES ('x', 'x', 'net_payment', 'debit', 1, 'ETB', 'a', 'b', 'signed')",
        "SELECT settlement.change('guard_posting', '{}', '{}')",
        "SELECT settlement.reading('new_id', '{}', '{}')",
    ];
    for attack in attacks {
        refused_by(&world, attack);
    }
}
