// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One day of movements, played twice from the same recorded inputs into two empty databases.
//! Compared is everything that the engine has written: journals, accounts, states and events.

use std::collections::BTreeMap;

use kit_ids::{Clock as _, Instant};
use proptest::prelude::*;
use proptest::strategy::ValueTree as _;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

use crate::random::runtime;
use crate::world::{World, key};

/// Every table that the engine writes.
const TABLES: &str = "SELECT schemaname || '.' || tablename FROM pg_tables \
    WHERE schemaname IN ('ledger', 'movement', 'wallet') ORDER BY 1";
/// The columns that the database fills from its own clock: a time, the number of the cause and
/// the number of an event, which begin with a time. Nothing else may differ.
const OWN_CLOCK: &str = "cause_id opened_at posted_at asked_at accepted_at activated_at acted_on";
const OWN_CLOCK_OF: [(&str, &str); 4] = [
    ("movement.confirmer", "at_ms"),
    ("movement.watch", "since_ms"),
    ("movement.kit_outbox", "id at"),
    // The stored answer says when the journal was posted.
    ("wallet.kit_requests", "answer first_at"),
];

/// One step of the day: who pays whom how much, how long after the step before, and whether the
/// customer confirms.
type Step = (usize, usize, i64, i64, bool);

fn recorded(steps: usize) -> Vec<Step> {
    let step = (0..4_usize, 0..4_usize, 1..6_000_i64, 1..120_i64, 0..10_u8);
    let step = step.prop_map(|(from, to, units, later, said)| (from, to, units, later, said > 0));
    let rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let tree = prop::collection::vec(step, steps).new_tree(&mut runner);
    tree.unwrap().current()
}

/// Plays the day into an empty database and answers what stands there and how each step ended.
async fn played(day: &[Step]) -> (World, Vec<String>) {
    let world = World::new().await;
    let mut people = Vec::new();
    for units in [10_000, 5_000, 1_000, 0] {
        people.push(world.person(units).await);
    }
    let mut ends = Vec::new();
    for (from, to, units, later, said) in day {
        let at = world.clock.now().unix_millis() + later * 1_000;
        world.clock.set(Instant::from_unix_millis(at).unwrap());
        let (from, to) = (&people[*from], &people[*to]);
        let end = match world.quote(from, to.wallet, *units).await {
            Err(refused) => format!("{refused:?}"),
            Ok(_) if !said => "left".to_owned(),
            Ok(quote) => match world.submit(from, &quote, key(world.next()), true).await {
                Err(refused) => format!("{refused:?}"),
                Ok(done) => format!("{done:?}"),
            },
        };
        ends.push(end);
    }
    (world, ends)
}

/// What stands in the database, by table, in an order that does not depend on the storage.
fn written(world: &World) -> BTreeMap<String, Vec<String>> {
    let of = |place: &str| {
        let own = OWN_CLOCK_OF.iter().find(|(table, _)| *table == place);
        let left_out = format!("{OWN_CLOCK} {}", own.map_or("", |(_, columns)| *columns));
        let row = format!("to_jsonb(t) - string_to_array('{left_out}', ' ')");
        let rows = world.db.ask(&format!(
            "SELECT {row} FROM {place} AS t ORDER BY ({row})::text"
        ));
        rows.lines().map(str::to_owned).collect()
    };
    let tables = world.db.ask(TABLES);
    tables
        .lines()
        .map(|place| (place.to_owned(), of(place)))
        .collect()
}

/// `ARC-092` without the columns of the clock of the database.
#[test]
fn the_same_inputs_give_the_same_journals_states_and_events() {
    let day = recorded(60);
    let other: Vec<Step> = day.iter().rev().copied().collect();
    let ((one, ends), (two, again), (different, _)) =
        runtime().block_on(async { tokio::join!(played(&day), played(&day), played(&other)) });
    assert_eq!(ends, again);
    let (one, two) = (written(&one), written(&two));
    for (place, rows) in &one {
        assert_eq!(Some(rows), two.get(place), "{place}");
    }
    assert_eq!(one.len(), two.len());
    // The day did something, and what was compared would show another day.
    for place in ["ledger.line", "movement.transition", "movement.kit_outbox"] {
        assert!(one[place].len() > 10, "{place}");
        assert_ne!(one[place], written(&different)[place], "{place}");
    }
    assert!(ends.iter().any(|end| end.contains("WLT-")), "{ends:?}");
}
