// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stop at every step boundary of every change, then the same request again and the worker: the
//! same state as after one whole run, and nothing asked of another module twice.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use kit_contract::{Body, Caller, Door, Operation};
use kit_flow::{Boundaries, Boundary, Watch};
use merchants::{CASES, OPERATIONS, Stand};
use serde_json::Value;

use crate::help::sale;
use crate::seed::ONCE;
use crate::stage::stage;
use crate::world::World;

type Reached = Arc<Mutex<BTreeSet<(String, String)>>>;

/// Ends the program at the given step boundary, counted from 1, and once only.
struct StopAt(AtomicU32, Reached);

impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        let named = (boundary.flow.to_owned(), boundary.step.to_owned());
        self.1.lock().unwrap().insert(named);
        let left = self.0.load(Ordering::SeqCst);
        self.0.store(left.saturating_sub(1), Ordering::SeqCst);
        assert!(left != 1, "stopped at {} {}", boundary.flow, boundary.step);
    }
}

/// What runs and is repeated.
#[derive(Clone)]
enum Act {
    Sample(Value),
    Paid,
    Worked,
}

impl Act {
    fn name(&self) -> String {
        match self {
            Self::Sample(case) => case["name"].as_str().unwrap().to_owned(),
            Self::Paid => "a payment".to_owned(),
            Self::Worked => "the worker".to_owned(),
        }
    }

    fn situation(&self) -> String {
        match self {
            Self::Sample(case) => case["given"].as_str().unwrap().to_owned(),
            Self::Paid => "shop+once".to_owned(),
            Self::Worked => "shop+paid+dispute".to_owned(),
        }
    }

    async fn run(&self, world: &World) {
        match self {
            Self::Sample(case) => {
                let name = case["operation"].as_str().unwrap();
                let first = OPERATIONS.iter().find(|o| o.name == name).unwrap().access[0].caller;
                let caller = case["caller"]
                    .as_str()
                    .map_or(first, |word| Caller::named(word).unwrap());
                let call = World::ask(name, caller)
                    .call()
                    .unwrap()
                    .with_key(World::key(1));
                let done = world
                    .call(&call, name, Body::new(case["request"].clone()))
                    .await;
                assert!(done.is_ok(), "{name}: {:?}", done.err());
            }
            Self::Paid => world
                .moves(1, sale(Some(ONCE), 1500, Stand::Completed))
                .await
                .unwrap(),
            Self::Worked => assert!(world.tends().await),
        }
    }
}

/// Generated names differ from run to run.
fn without_ids(told: &str) -> String {
    let generated = |word: &str| {
        let hex = word.chars().all(|c| c.is_ascii_alphanumeric());
        (hex && word.len() >= 26) || (word.len() == 36 && word.matches('-').count() == 4)
    };
    told.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|word| !generated(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Everything that counts as an effect, without the generated IDs.
fn shape(world: &World) -> (String, Vec<String>) {
    let rows = world.db.ask(
        "SELECT string_agg(c.relname || ':' || (xpath('/row/c/text()', query_to_xml(format( \
             'SELECT count(*) AS c FROM merchants.%I', c.relname), false, true, '')))[1]::text, \
             ' ' ORDER BY c.relname) FROM pg_class AS c WHERE c.relkind = 'r' \
         AND c.relnamespace = 'merchants'::regnamespace \
         AND (c.relname NOT LIKE 'kit%' OR c.relname = 'kit_outbox')",
    );
    let states = world.db.ask(
        "SELECT concat_ws(' | ', \
         (SELECT string_agg(concat_ws(':', state, etag, kind, public_name, proposed_name, category, reason_code, \
             wallet_id), ',' ORDER BY row_id) FROM merchants.merchant), \
         (SELECT string_agg(concat_ws(':', state, amount, refunded, movement_id), ',' \
             ORDER BY row_id) FROM merchants.payment), \
         (SELECT string_agg(concat_ws(':', state, amount, movement_id, quote_id), ',' \
             ORDER BY row_id) FROM merchants.refund), \
         (SELECT string_agg(concat_ws(':', state, used_count), ',' ORDER BY row_id) \
             FROM merchants.link), \
         (SELECT string_agg(state, ',' ORDER BY row_id) FROM merchants.code), \
         (SELECT string_agg(state, ',' ORDER BY row_id) FROM merchants.dispute_notice), \
         (SELECT count(*) || ':' || count(closed_at) FROM merchants.shift), \
         (SELECT count(*) || ':' || count(revoked_at) FROM merchants.api_key), \
         (SELECT count(*) FROM merchants.person_access WHERE active), \
         (SELECT count(*) || ':' || count(done_at) FROM merchants.errand))",
    );
    // What is told outside, once each: a name that comes again is the same act there.
    let told: BTreeSet<String> = world
        .outside
        .state()
        .calls
        .iter()
        .map(|call| without_ids(call))
        .collect();
    (format!("{rows} | {states}"), told.into_iter().collect())
}

async fn run(act: &Act, stop: u32, reached: &Reached) -> (Arc<World>, bool) {
    let mut world = stage(act.situation()).await;
    let watch = Arc::new(StopAt(AtomicU32::new(stop), Arc::clone(reached)));
    world.module.watched_by(Boundaries::watched(watch.clone()));
    let world = Arc::new(world);
    let first = {
        let (world, act) = (Arc::clone(&world), act.clone());
        tokio::spawn(async move { act.run(&world).await }).await
    };
    // Only the call is stopped, never what takes up the rest.
    watch.0.store(0, Ordering::SeqCst);
    let stopped = first.is_err_and(|failed| {
        let panic = failed.into_panic();
        let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(
            message.starts_with("stopped at"),
            "{}: {message}",
            act.name()
        );
        true
    });
    if stopped {
        act.run(&world).await;
    }
    assert!(world.tends().await && world.tends().await, "{}", act.name());
    (world, stopped)
}

/// Every stop of one act; what differs from the whole run.
async fn every_stop(act: Act, reached: Reached) -> Vec<String> {
    let mut wrong = Vec::new();
    let whole = shape(&run(&act, 0, &reached).await.0);
    let mut stops = 0_u32;
    loop {
        let (world, stopped) = run(&act, stops + 1, &reached).await;
        if !stopped {
            break;
        }
        stops += 1;
        let left = shape(&world);
        if left != whole {
            wrong.push(format!(
                "{} stop {stops}:\n{left:?}\nnot\n{whole:?}",
                act.name()
            ));
        }
        assert!(stops < 40, "{} never runs through", act.name());
    }
    if stops == 0 {
        wrong.push(format!("{} has no boundary", act.name()));
    }
    wrong
}

/// The first answered sample of every change, the news of a payment and the worker.
fn acts() -> Vec<Act> {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let first = |operation: &Operation| {
        let own =
            |case: &&Value| case["operation"] == operation.name && case.get("answer").is_some();
        Act::Sample(cases.iter().find(own).unwrap().clone())
    };
    let changes = OPERATIONS.iter().filter(|o| o.changes());
    changes.map(first).chain([Act::Paid, Act::Worked]).collect()
}

async fn part(number: usize) {
    let reached = Reached::default();
    let mut all = tokio::task::JoinSet::new();
    for act in acts().into_iter().skip(number).step_by(4) {
        all.spawn(every_stop(act, Arc::clone(&reached)));
    }
    let wrong: Vec<String> = all.join_all().await.into_iter().flatten().collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

macro_rules! parts {
    ($($name:ident $number:literal,)+) => {
        $(#[tokio::test(flavor = "multi_thread")]
        async fn $name() {
            part($number).await;
        })+
    };
}

parts! {
    a_stop_changes_nothing_in_the_end_0 0,
    a_stop_changes_nothing_in_the_end_1 1,
    a_stop_changes_nothing_in_the_end_2 2,
    a_stop_changes_nothing_in_the_end_3 3,
}
