// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The comparison of statements with movements: every rule, every kind of difference, corrected
//! and missing statements, and the same result whatever the order and wherever the work stops.

use kit_ids::Instant;
use settlement::*;

use crate::far::{DAY, at, crossing, entry, statement};
use crate::faults::events;
use crate::world::{World, days_ago};

/// Compares one day of one source and tells lines, exceptions and movements that are not matched.
async fn compared(
    world: &World,
    source: &str,
    (head, entries): (Head, Vec<Entry>),
    crossings: Vec<Crossing>,
) -> String {
    let head = Head {
        source: source.to_owned(),
        ..head
    };
    {
        let far = &mut world.parts.state().far;
        far.statements = vec![(head, entries)];
        far.crossings = crossings;
    }
    again(world, source).await
}

async fn again(world: &World, source: &str) -> String {
    let mut context = world.context();
    let done = world.module.compare(&mut context, source, DAY).await;
    assert_eq!(done, Ok(()));
    found(world, source)
}

fn found(world: &World, source: &str) -> String {
    world.ask(&format!(
        "SELECT concat_ws(' ', (SELECT string_agg(concat_ws(':', l.position, l.result, m.rule, \
         nullif(m.difference, 0)), ' ' ORDER BY l.position) FROM settlement.statement s \
         JOIN settlement.statement_line l ON l.statement_row = s.row_id LEFT JOIN settlement.match m \
         ON m.row_id = l.match_row WHERE s.source = '{source}' AND s.state <> 'replaced'), \
         (SELECT '| ' || string_agg(concat_ws(':', e.kind, e.amount, CASE WHEN e.customer_charged \
         THEN 'charged' END), ' ' ORDER BY e.kind, e.amount) FROM settlement.exception e \
         WHERE e.source = '{source}' AND e.state <> 'resolved'))"
    ))
}

fn state_of(world: &World, source: &str) -> String {
    world.ask(&format!(
        "SELECT state FROM settlement.run WHERE source = '{source}'"
    ))
}

fn booked(world: &World, source: &str) -> String {
    world.ask(&format!(
        "SELECT string_agg(concat_ws(':', p.purpose, p.side, p.amount), ' ' ORDER BY p.purpose, \
         p.side) FROM settlement.posting p JOIN settlement.run r ON r.id = p.belongs \
         WHERE r.source = '{source}' AND p.state = 'prepared'"
    ))
}

fn reports(world: &World) -> Vec<(bool, String)> {
    let far = &world.parts.state().far;
    let report = |e: &(String, Errand)| match &e.1 {
        Errand::Report {
            executed, evidence, ..
        } => Some((*executed, evidence.clone())),
        _ => None,
    };
    far.errands.iter().filter_map(report).collect()
}

async fn tended(world: &World) {
    let done = world.module.tend(&mut world.context()).await;
    assert_eq!(done, Ok(()));
}

// Verifies: STL-060 (I), STL-061 (I), STL-062 (I), STL-066 (I), STL-068 (I).
// Example: STL-061/a (I).
// Example: STL-062/a (I).
#[tokio::test]
async fn every_rule_matches_what_it_names_and_the_rest_is_an_exception() {
    let world = World::new().await;
    // 1 by key, 2 by reference, 3 by the outside reference, 4 by structured reference, 6 alone.
    let mut lines = vec![
        entry(1, "", -1000),
        entry(2, "R2", 2000),
        entry(3, "", 3000),
        entry(4, "", -4000),
        entry(5, "", 5000),
    ];
    let mut moved = vec![
        crossing("", -1000),
        crossing("R2", 2000),
        crossing("", 3000),
        crossing("", -4000),
        crossing("", 5000),
        crossing("", -4000),
    ];
    lines[0].request_key = Some("key-1".to_owned());
    moved[0].request_key = Some("key-1".to_owned());
    moved[2].external_ref = Some(lines[2].external_ref.clone());
    lines[3].structured_reference = Some("RF18".to_owned());
    moved[3].structured_reference = Some("RF18".to_owned());
    let seen = compared(&world, "rules", statement(0, lines), moved).await;
    let rules = "1:matched:1 2:matched:2 3:matched:3 4:matched:4 5:matched:6";
    // The second movement of 4000 left the customer and does not stand in the statement.
    assert_eq!(seen, format!("{rules} | missing_outside:4000:charged"));
    assert_eq!(state_of(&world, "rules"), "finished");
    assert_eq!(
        booked(&world, "rules"),
        "settled:credit:10000 settled:debit:5000"
    );

    // A file whose parts add up within the tolerance, and one beyond it.
    let mut whole = entry(1, "", -120_431_002);
    whole.external_ref = "file-7".to_owned();
    let part = |amount| {
        let mut one = crossing("", amount);
        one.part_of = Some("file-7".to_owned());
        one
    };
    let mut parts: Vec<Crossing> = (0..411).map(|_| part(-292_000)).collect();
    parts.push(part(-(120_431_000 - 411 * 292_000)));
    let seen = compared(
        &world,
        "sum",
        statement(200_000_000, vec![whole.clone()]),
        parts,
    )
    .await;
    assert_eq!(seen, "1:matched:5:2");
    let named =
        "SELECT count(*) FROM settlement.crossing WHERE source = 'sum' AND result = 'matched'";
    assert_eq!(world.ask(named), "412");
    assert_eq!(
        booked(&world, "sum"),
        "cost:debit:2 settled:debit:120431000"
    );
    let parts = vec![part(-120_430_000)];
    let seen = compared(&world, "over", statement(200_000_000, vec![whole]), parts).await;
    assert_eq!(seen, "1:exception | amount_differs:1002");

    // Two candidates: nobody guesses.
    let two = vec![crossing("A", 25_000), crossing("B", 25_000)];
    let seen = compared(&world, "two", statement(0, vec![entry(1, "", 25_000)]), two).await;
    let both = "1:exception | missing_outside:25000 missing_outside:25000 unknown_credit:25000";
    assert_eq!(seen, both);
}

// Verifies: STL-064 (F), STL-065 (U), STL-066 (U), STL-081 (I), STL-085 (F).
// Example: STL-064/a (I).
// Example: STL-081/a (I).
#[tokio::test]
async fn every_difference_opens_the_exception_of_its_kind() {
    let world = World::new().await;
    let lines = |lines| statement(100_000_000, lines);
    let one = |change: fn(&mut Crossing)| {
        let mut one = crossing("R", -250_000);
        change(&mut one);
        vec![one]
    };
    let line = |amount| lines(vec![entry(1, "R", amount)]);

    let seen = compared(
        &world,
        "failed",
        line(-250_000),
        one(|c| c.completed = Some(false)),
    )
    .await;
    assert_eq!(seen, "1:exception | contradicts_final:250000");
    assert_eq!(booked(&world, "failed"), "unclear:debit:250000");

    let seen = compared(&world, "amount", line(-249_000), one(|_| ())).await;
    assert_eq!(seen, "1:exception | amount_differs:1000");

    let late = one(|c| "2026-11-27".clone_into(&mut c.business_date));
    let seen = compared(&world, "date", line(-250_000), late).await;
    assert_eq!(seen, "1:exception | date_differs:250000");

    let twice = lines(vec![entry(1, "R", -250_000), entry(2, "R", -250_000)]);
    let seen = compared(&world, "twice", twice, one(|_| ())).await;
    assert_eq!(seen, "1:matched:2 2:exception | executed_twice:250000");

    let seen = compared(
        &world,
        "gone",
        lines(vec![entry(1, "", -250_000)]),
        Vec::new(),
    )
    .await;
    assert_eq!(seen, "1:exception | missing_inside:250000");
    let highest = "SELECT count(*) FROM settlement.errand WHERE task = 'alert' \
                   AND what->>'highest' = 'true'";
    assert_eq!(world.ask(highest), "1");

    let foreign = one(|c| (c.currency, c.amount) = ("USD".to_owned(), 5000));
    let seen = compared(&world, "money", line(-251_000), foreign.clone()).await;
    assert_eq!(seen, "1:exception | currency_differs:251000");
    let mut named = entry(1, "R", -251_000);
    named.named = Some(("USD".to_owned(), 5000));
    let seen = compared(&world, "rate", lines(vec![named]), foreign).await;
    assert_eq!(seen, "1:matched:2:1000");
    assert_eq!(
        booked(&world, "rate"),
        "cost:debit:1000 settled:debit:250000"
    );

    let mut back = entry(2, "", 250_000);
    back.reverses_entry_ref = Some("FT26334-1".to_owned());
    let both = lines(vec![entry(1, "R", -250_000), back.clone()]);
    let seen = compared(&world, "back", both, one(|_| ())).await;
    let missing = "1:cancelled_out 2:cancelled_out | missing_outside:250000:charged";
    assert_eq!(seen, missing);

    let seen = compared(&world, "empty", lines(Vec::new()), one(|_| ())).await;
    assert_eq!(seen, "| missing_outside:250000:charged");
    let due = "SELECT due_at < now() + interval '2 days' FROM settlement.exception \
               WHERE source = 'empty'";
    assert_eq!(world.ask(due), "t");
}

// Verifies: STL-065 (P), STL-083 (P).
#[tokio::test]
async fn a_line_that_is_taken_back_a_day_later_contradicts_its_match() {
    let world = World::new().await;
    let first = statement(0, vec![entry(1, "R", 9000)]);
    let seen = compared(&world, "bank", first.clone(), vec![crossing("R", 9000)]).await;
    assert_eq!(seen, "1:matched:2");
    let mut back = entry(1, "", -9000);
    (back.external_ref, back.reverses_entry_ref) =
        ("FT-9".to_owned(), Some("FT26334-1".to_owned()));
    let mut second = statement(9000, vec![back]);
    next_day(&mut second.0, "bank");
    world.parts.state().far.statements = vec![second];
    world.parts.state().far.crossings = Vec::new();
    let mut context = world.context();
    let done = world
        .module
        .compare(&mut context, "bank", "2026-12-01")
        .await;
    assert_eq!(done, Ok(()));
    let seen = "1:cancelled_out 1:cancelled_out | contradicts_final:9000";
    assert_eq!(found(&world, "bank"), seen);
}

fn next_day(head: &mut Head, source: &str) {
    source.clone_into(&mut head.source);
    "2026-335".clone_into(&mut head.number);
    head.before = Some("2026-334".to_owned());
    "2026-12-01".clone_into(&mut head.business_date);
    head.covers_from = at("2026-11-30T21:00:00.000Z");
    head.covers_to = at("2026-12-01T21:00:00.000Z");
}

// Verifies: STL-063 (F), STL-053 (F).
// Example: STL-063/a (I).
#[tokio::test]
async fn an_unknown_outcome_gets_evidence_only_from_what_the_statement_covers() {
    let world = World::new().await;
    let unknown = |reference, ends: Instant| {
        let mut one = crossing(reference, -75_000);
        (one.completed, one.ends_at) = (None, ends);
        one
    };
    let within = at("2026-11-30T12:00:00.000Z");
    let moved = vec![
        unknown("SEEN", within),
        unknown("ABSENT", within),
        // The outside system can still carry it out after the end of this statement.
        unknown("LATER", at("2026-12-01T06:00:00.000Z")),
    ];
    let lines = statement(1_000_000, vec![entry(1, "SEEN", -75_000)]);
    let seen = compared(&world, "network", lines, moved).await;
    assert_eq!(seen, "1:matched:2");
    tended(&world).await;
    let mut said = reports(&world);
    said.sort();
    let expected = [
        (false, "statement".to_owned()),
        (true, "FT26334-1".to_owned()),
    ];
    assert_eq!(said, expected);
    // The same day again tells nothing new.
    tended(&world).await;
    assert_eq!(reports(&world).len(), 2);
}

// Verifies: STL-053 (I), STL-084 (F), STL-090 (I).
#[tokio::test]
async fn without_its_statement_a_run_waits_and_nothing_is_judged() {
    let world = World::new().await;
    world.parts.state().far.crossings = vec![crossing("R", -5000)];
    assert_eq!(again(&world, "bank").await, "");
    assert_eq!(state_of(&world, "bank"), "waiting");
    world.parts.state().far.day.late_at = days_ago(1);
    for _ in 0..2 {
        assert_eq!(again(&world, "bank").await, "| statement_missing:0");
    }
    assert_eq!(state_of(&world, "bank"), "waiting");
    // Time never ends it: every business day tells it again.
    let overdue = "ALTER TABLE settlement.exception DISABLE TRIGGER ALL; UPDATE \
                   settlement.exception SET opened_at = now() - interval '2 days', \
                   due_at = now() - interval '1 day'; \
                   ALTER TABLE settlement.exception ENABLE TRIGGER ALL";
    world.ask(overdue);
    for day in ["2026-12-01", "2026-12-01", "2026-12-02"] {
        day.clone_into(&mut world.parts.state().today);
        tended(&world).await;
    }
    let told = |world: &World| {
        let far = &world.parts.state().far;
        let overdue = |e: &&(String, Errand)| e.0.starts_with("alert/overdue/");
        far.errands.iter().filter(overdue).count()
    };
    assert_eq!(told(&world), 2);
    // The late statement ends it, and only now the day is judged.
    let (head, entries) = statement(100_000, vec![entry(1, "R", -5000)]);
    let head = Head {
        source: "bank".to_owned(),
        ..head
    };
    world.parts.state().far.statements = vec![(head, entries)];
    assert_eq!(again(&world, "bank").await, "1:matched:2");
    assert_eq!(state_of(&world, "bank"), "finished");
    assert_eq!(events(&world, "reconciliationFinished"), "1");
}

// Verifies: STL-052 (I), STL-052 (P).
// Example: STL-052/a (I).
#[tokio::test]
async fn a_gap_is_told_compared_and_not_booked_until_it_is_closed() {
    let world = World::new().await;
    let first = statement(720_000_000 - 1000, vec![entry(1, "A", 1000)]);
    compared(&world, "bank", first.clone(), vec![crossing("A", 1000)]).await;
    let mut second = statement(715_000_000, vec![entry(1, "B", 700)]);
    next_day(&mut second.0, "bank");
    let moved = Crossing {
        business_date: "2026-12-01".to_owned(),
        ..crossing("B", 700)
    };
    world.parts.state().far.statements = vec![second];
    world.parts.state().far.crossings = vec![moved];
    let mut context = world.context();
    let run = world
        .module
        .compare(&mut context, "bank", "2026-12-01")
        .await;
    assert_eq!(run, Ok(()));
    let seen = "1:matched:2 1:matched:2 | balance_break:5000000";
    assert_eq!(found(&world, "bank"), seen);
    assert_eq!(booked(&world, "bank"), "settled:credit:1000");
}

// Verifies: STL-054 (I), STL-054 (P).
// Example: STL-054/a (I).
#[tokio::test]
async fn a_corrected_statement_keeps_what_did_not_change() {
    let world = World::new().await;
    let line = |n: u32, amount| entry(n, &format!("R{n}"), amount);
    let whole = |changed| {
        let lines = (1..=1000).map(|n| line(n, if n == 500 { changed } else { 50_000 }));
        statement(0, lines.collect())
    };
    let moved = (1..=1000)
        .map(|n: u32| crossing(&format!("R{n}"), 50_000))
        .collect();
    let matched = "SELECT count(*) FROM settlement.match WHERE ended_at IS NULL";
    compared(&world, "bank", whole(50_000), moved).await;
    assert_eq!(world.ask(matched), "1000");
    let ids = "SELECT md5(string_agg(m.id::text, ',' ORDER BY l.external_ref)) FROM \
               settlement.statement s JOIN settlement.statement_line l ON l.statement_row = s.row_id \
               JOIN settlement.match m ON m.row_id = l.match_row \
               WHERE s.state <> 'replaced' AND l.position <> 500";
    let before = world.ask(ids);
    // Nobody has signed it: the correction is not taken.
    let (mut head, entries) = whole(5000);
    (head.source, head.version, head.raw_hash) = ("bank".to_owned(), 2, "d5".repeat(32));
    let wanted = Wanted {
        source: head.source.clone(),
        account_id: head.account_id.clone(),
        kind: head.kind.clone(),
        business_date: head.business_date.clone(),
        file_ref: None,
    };
    let mut context = world.context();
    world.parts.state().far.statements = vec![(head.clone(), entries.clone())];
    let taken = world.module.take_statement(&mut context, &wanted).await;
    assert_eq!(taken, Err(SettlementError::StatementNotSigned));
    assert_eq!(world.ask(matched), "1000");
    head.accepted_by = Some(("stf_a".to_owned(), "stf_b".to_owned()));
    world.parts.state().far.statements = vec![(head, entries)];
    for _ in 0..2 {
        let taken = world.module.take_statement(&mut context, &wanted).await;
        assert_eq!(taken, Ok(()));
    }
    assert_eq!(world.ask(matched), "999");
    assert_eq!(world.ask(ids), before);
    let open = "SELECT kind, amount FROM settlement.exception WHERE state = 'open' ORDER BY kind";
    assert_eq!(world.ask(open), "statement_changed|45000");
}
