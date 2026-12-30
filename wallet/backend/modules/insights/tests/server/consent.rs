// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Consent over every operation, job and step: without it nothing is computed, stored, shown.

use core::panic::Location;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::time::Duration;
use std::sync::Arc;

use insights::{Consented, OPERATIONS};
use kit_contract::Caller;
use kit_contract::testing::{Ask, OTHER_PERSON, PERSON};
use kit_flow::{Boundaries, Boundary, Watch};
use serde_json::{Value, json};

use crate::interface::{caller, situation};
use crate::others::{ACCOUNT, RECORD, entry, yes};
use crate::world::{World, person};

const E1: &str = "019b0000-0000-7000-8000-0000000000e1";
const B1: &str = "019b0000-0000-7000-8000-0000000000b1";
const C1: &str = "019b0000-0000-7000-8000-0000000000c1";

/// A request for each declared operation. A new operation stops the tests here until it has one.
#[expect(
    clippy::panic,
    reason = "a test stops at an operation without a word on consent"
)]
pub(crate) fn request(name: &str) -> (Caller, Value) {
    let body = match name {
        "GetOverview" | "GetSpending" | "ListBudgets" | "ListRecurring" | "GetQuality" => json!({}),
        "SetCategory" => json!({ "entryId": E1, "category": "food.drinks", "etag": "1" }),
        "Export" => json!({ "position": 0 }),
        "SetBudget" => crate::budgets::budget("health", 500),
        "DeleteBudget" => json!({ "budgetId": B1, "etag": "1" }),
        "SetRecurring" => json!({ "recurringId": C1, "decision": "INSIGHT_DECISION_CONFIRM" }),
        "GetForecast" => json!({ "accountId": ACCOUNT }),
        "GetCreditScore" => json!({ "refresh": true }),
        "GetYearSummary" => json!({ "year": 2026 }),
        "Recalculate" => json!({ "partyId": PERSON }),
        "DismissTip" => json!({ "tipCode": "tip.recurring" }),
        other => panic!("say here what consent means for {other}"),
    };
    let kind = match name {
        "Recalculate" | "GetQuality" => Caller::Staff,
        _ => Caller::Customer,
    };
    (kind, body)
}

/// The tables of the module that name a person, but for the state of the analysis itself.
fn tables(world: &World) -> Vec<String> {
    let found = world.one(
        "SELECT string_agg(table_name, ',' ORDER BY table_name) FROM information_schema.columns
         WHERE table_schema = 'insight' AND column_name = 'party_id'
             AND table_name NOT IN ('status', 'ended')",
    );
    found.split(',').map(str::to_owned).collect()
}

fn rows(world: &World, party: &str) -> String {
    let each: Vec<String> = tables(world)
        .iter()
        .map(|t| {
            format!("SELECT '{t}' || t::text AS r FROM insight.{t} AS t WHERE party_id = '{party}'")
        })
        .collect();
    world.one(&format!(
        "SELECT coalesce(string_agg(r, E'\\n' ORDER BY r), '') FROM ({}) AS x",
        each.join(" UNION ALL ")
    ))
}

/// Everything that would show that something was computed, stored or sent.
fn kept(world: &World) -> String {
    let sent = world.one("SELECT count(*) FROM insight.kit_outbox");
    format!(
        "{}\n{}\n{sent}",
        rows(world, PERSON),
        rows(world, OTHER_PERSON)
    )
}

async fn jobs(world: &World) {
    let mut context = world.context();
    let module = &world.module;
    let _ = module.consent_given(&mut context, person()).await;
    let _ = module.sync(&mut context, person(), 3).await;
    let _ = module.renew(&mut context, person()).await;
    let _ = module.sync_due(&mut context, None, 10).await;
    let _ = module.renew_all(&mut context, None, 10).await;
    let _ = module.check_forecasts(&mut context).await;
}

async fn all_refused(world: &World, given: &str) {
    for (key, operation) in (1..).zip(OPERATIONS) {
        let name = operation.name;
        let (kind, body) = request(name);
        // Staff figures name no person; the deletion test below holds them to the consent.
        if name == "GetQuality" {
            continue;
        }
        let done = world.call_as(&caller(name, kind), name, key, body).await;
        if name == "GetOverview" {
            let shown = done.unwrap();
            assert!(shown.get("totals").is_none(), "{given}: {shown}");
        } else {
            assert!(done.is_err(), "{given}, {name}: {done:?}");
        }
    }
}

// Verifies: INS-001, INS-003, INS-006.
#[tokio::test(flavor = "multi_thread")]
async fn no_operation_and_no_job_works_without_a_consent_that_holds() {
    for given in ["no", "held", "silent", "hangs", "age unknown", "minor"] {
        let mut world = situation("").await;
        if given == "hangs" {
            world = world.changed(|s| s.answer_within = Duration::from_millis(20));
        }
        {
            let mut said = world.others.said();
            said.history.push(entry(9, 70, "2026-12-02"));
            match given {
                "no" => said.consent = Some(Consented::No),
                "held" => said.consent = Some(Consented::Held),
                "silent" => said.consent = None,
                "hangs" => said.consent_hangs = true,
                "age unknown" => said.minor = None,
                _ => said.minor = Some(true),
            }
        }
        let before = kept(&world);
        let both = async {
            all_refused(&world, given).await;
            jobs(&world).await;
        };
        let answered = tokio::time::timeout(Duration::from_secs(30), both).await;
        assert!(answered.is_ok(), "{given}: a call waits for a silent part");
        // After a no, a page that reads again may delete; nothing may appear.
        if given == "no" {
            assert!(before.contains("entry("));
            let after = kept(&world);
            let new: Vec<&str> = after
                .lines()
                .filter(|l| l.starts_with(char::is_alphabetic) && !before.contains(l))
                .collect();
            assert!(new.is_empty(), "{new:?}");
        } else {
            assert_eq!(kept(&world), before, "{given}");
        }
    }
}

// Verifies: INS-001, INS-003, INS-004.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_end_nothing_is_left_or_counted_and_the_database_takes_nothing() {
    let world = situation("").await;
    world
        .ask("SetCategory", 90, request("SetCategory").1)
        .await
        .unwrap();
    let figures = async |world: &World| {
        let ask = caller("GetQuality", Caller::Staff);
        world
            .call_as(&ask, "GetQuality", 91, json!({}))
            .await
            .unwrap()
    };
    let with = figures(&world).await;
    // The deletion fails: what is still there is read by nobody, staff figures included.
    world.one(
        "CREATE FUNCTION insight.fail() RETURNS trigger LANGUAGE plpgsql
         AS $$ BEGIN RAISE EXCEPTION 'broken'; END $$;
         CREATE TRIGGER fail BEFORE DELETE ON insight.entry
         FOR EACH ROW EXECUTE FUNCTION insight.fail()",
    );
    let mut context = world.context();
    let ended = world
        .module
        .consent_ended(&mut context, person(), None)
        .await;
    assert!(ended.is_err());
    world.others.said().consent = Some(yes(RECORD));
    all_refused(&world, "erasing").await;
    let without = figures(&world).await;
    assert_ne!(with["correctedShare"], without["correctedShare"]);
    world.one("DROP TRIGGER fail ON insight.entry");
    world.module.sweep(&mut context, None, 10).await.unwrap();
    assert_eq!(rows(&world, PERSON), "");
    all_refused(&world, "ended").await;
    jobs(&world).await;
    assert_eq!(rows(&world, PERSON), "");
    // A slow job that writes now is refused, table by table.
    for table in tables(&world) {
        let said = world
            .as_module(&format!(
                "INSERT INTO insight.{table} (party_id) VALUES ('{PERSON}')"
            ))
            .unwrap_err();
        assert!(
            said.contains("no consent holds") || said.contains("permission denied"),
            "{table}: {said}"
        );
    }
}

// Verifies: INS-007.
#[tokio::test(flavor = "multi_thread")]
async fn another_person_neither_sees_nor_changes_anything() {
    let world = situation("").await;
    let before = rows(&world, PERSON);
    for (key, operation) in (1..).zip(OPERATIONS) {
        let name = operation.name;
        let (kind, body) = request(name);
        if kind != Caller::Customer {
            continue;
        }
        let ask = Ask::new(operation, kind).unwrap().another();
        let done = world.call_as(&ask, name, key, body).await;
        if matches!(name, "SetCategory" | "DeleteBudget" | "SetRecurring") {
            assert!(done.is_err(), "{name}: {done:?}");
        }
        let shown = format!("{done:?}");
        for theirs in [E1, B1, C1] {
            assert!(!shown.contains(theirs), "{name}: {shown}");
        }
    }
    assert_eq!(rows(&world, PERSON), before);
}

/// Ends the consent at one step of a flow, as the event would.
struct Ends {
    left: AtomicU32,
    deleted: AtomicBool,
    reached: AtomicBool,
    world: World,
}

impl Watch for Ends {
    fn reached(&self, _: Boundary, _: &'static Location<'static>) {
        if self.left.fetch_sub(1, Ordering::SeqCst) != 0 {
            return;
        }
        self.reached.store(true, Ordering::SeqCst);
        self.world.others.said().consent = Some(Consented::No);
        // Where the flow holds the person, the end waits for it: it is run after the flow.
        let done = self.world.as_module(&format!(
            "SET LOCAL lock_timeout = '200ms';
             SELECT insight.end_analysis('{PERSON}', '{RECORD}', 100);
             SELECT insight.erase('{PERSON}')"
        ));
        if let Err(said) = &done {
            assert!(said.contains("lock timeout"), "{said}");
        }
        self.deleted.store(done.is_ok(), Ordering::SeqCst);
    }
}

async fn flow(world: &World, name: &str) {
    let mut context = world.context();
    match name {
        "consent_given" => {
            let _ = world.module.consent_given(&mut context, person()).await;
        }
        "sync" => {
            let _ = world.module.sync(&mut context, person(), 3).await;
        }
        "renew" => {
            let _ = world.module.renew(&mut context, person()).await;
        }
        operation => {
            let (kind, body) = request(operation);
            let ask = caller(operation, kind);
            let _ = world.call_as(&ask, operation, 50, body).await;
        }
    }
}

// Verifies: INS-003, INS-004.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own")]
async fn a_consent_that_ends_at_any_step_of_any_flow_leaves_no_row() {
    let names = OPERATIONS.iter().map(|o| o.name);
    for name in names.chain(["consent_given", "sync", "renew"]) {
        for step in 0.. {
            let world = situation("").await;
            world.others.said().history = (1..4)
                .map(|n| entry(n + 20, 90, &format!("2026-{:02}-03", n + 9)))
                .collect();
            let ends = Arc::new(Ends {
                left: AtomicU32::new(step),
                deleted: AtomicBool::new(false),
                reached: AtomicBool::new(false),
                world: world.clone(),
            });
            let mut watched = world.clone();
            watched.module = world
                .module
                .clone()
                .watched_by(Boundaries::watched(ends.clone()));
            tokio::spawn(async move { flow(&watched, name).await })
                .await
                .unwrap();
            if !ends.reached.load(Ordering::SeqCst) {
                break;
            }
            if !ends.deleted.load(Ordering::SeqCst) {
                let mut context = world.context();
                world
                    .module
                    .consent_ended(&mut context, person(), None)
                    .await
                    .unwrap();
            }
            assert_eq!(rows(&world, PERSON), "", "{name} at step {step}");
        }
    }
}

// Verifies: INS-001, INS-006.
#[tokio::test(flavor = "multi_thread")]
async fn a_consent_withdrawn_while_the_accounts_are_asked_shows_nothing() {
    let cash = |n: u32| entry(n, 100, &format!("2026-{n:02}-03"));
    let history: Vec<_> = (5..=11).map(cash).collect();
    for (name, silent, balance) in [
        ("GetYearSummary", false, true),
        ("GetForecast", false, true),
        // The two ways to the stored forecast.
        ("GetForecast", true, true),
        ("GetForecast", false, false),
    ] {
        let world = World::new().await;
        let mut held = crate::others::account(ACCOUNT, 1_000);
        if !balance {
            held.balance = None;
        }
        world.others.said().accounts = Some(vec![held]);
        world.synced(history.clone()).await;
        let mut context = world.context();
        world.module.renew(&mut context, person()).await.unwrap();
        {
            let mut said = world.others.said();
            said.after_accounts = Some(Consented::No);
            if silent {
                said.accounts = None;
            }
        }
        let done = world.ask(name, 1, request(name).1).await;
        assert_eq!(
            done,
            Err("WLT-2350".to_owned()),
            "{name} {silent} {balance}"
        );
    }
}

// Verifies: INS-003, INS-046.
#[tokio::test(flavor = "multi_thread")]
async fn the_forecast_errors_of_an_ended_analysis_are_not_in_the_staff_figures() {
    let world = situation("").await;
    world.one(&format!(
        "ALTER TABLE insight.forecast DISABLE TRIGGER USER;
         INSERT INTO insight.forecast (party_id, account_id, made_on, consent_no, currency,
             made_at, incomplete, expected, low, high, actual_7, actual_30, cause_id)
         SELECT '{PERSON}', '{ACCOUNT}', day, 0, 'XAF', '2026-12-01T00:00:00.000Z', false,
             array_fill(500, ARRAY[30]), array_fill(0, ARRAY[30]), array_fill(900, ARRAY[30]),
             700, 800, gen_random_uuid()
         FROM unnest(ARRAY[date '2026-12-05', date '2026-11-12']) AS day;
         ALTER TABLE insight.forecast ENABLE TRIGGER USER"
    ));
    let figures = async |key| {
        let ask = caller("GetQuality", Caller::Staff);
        let done = world.call_as(&ask, "GetQuality", key, json!({})).await;
        done.unwrap()["forecastErrors"].clone()
    };
    assert_eq!(figures(1).await.as_array().map(Vec::len), Some(1));
    let end = format!("SELECT insight.end_analysis('{PERSON}', '{RECORD}', 100)");
    world.as_module(&end).unwrap();
    assert_eq!(figures(2).await, Value::Null);
}
