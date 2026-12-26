// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Recurring payments, the forecast, its warning and its accuracy.

use core::time::Duration;

use insights::{
    Balance, Counterparty, Direction, Entry, EntryState, Holding, OwnAccount, Source, Upcoming,
};
use kit_contract::testing::PERSON;
use kit_ids::{CalendarDate, Instant};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::others::{ACCOUNT, account, entry};
use crate::stops::mortal;
use crate::world::{World, other, person};

fn days_back(n: u32) -> String {
    // The days before 15 December 2026.
    let months = [("12", 14), ("11", 30), ("10", 31), ("09", 30)];
    let mut left = n;
    for (month, days) in months {
        if left <= days {
            return format!("2026-{month}-{:02}", days + 1 - left);
        }
        left -= days;
    }
    unreachable!("at most 115 days back")
}

/// 90 days of mean 100.00 and standard deviation 40.00.
pub(crate) fn spending() -> Vec<Entry> {
    (1..=90)
        .map(|n| {
            let amount = if n % 2 == 0 { 6_000 } else { 14_000 };
            entry(n, amount, &days_back(n))
        })
        .collect()
}

fn xaf(minor: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), minor)
}

fn rent(day: &str) -> Upcoming {
    Upcoming {
        party: person(),
        account: ACCOUNT.to_owned(),
        due: CalendarDate::parse(day).unwrap(),
        amount: xaf(250_000),
        direction: Direction::Out,
        counterparty: Some(Counterparty::Outside("landlord".to_owned())),
    }
}

fn at(world: &World, day: &str) {
    let now = format!("{day}T09:00:00.000Z");
    world.clock.set(Instant::parse(&now).unwrap());
}

/// The example of §4 with `insight.lowBalance` 500.00.
async fn example() -> World {
    let world = World::new()
        .await
        .changed(|s| s.low_balance = vec![xaf(50_000)]);
    {
        let mut said = world.others.said();
        said.accounts = Some(vec![account(ACCOUNT, 300_000)]);
        said.upcoming = vec![rent("2026-12-20")];
    }
    world
}

async fn forecast(world: &World) -> Result<Value, String> {
    let request = json!({ "accountId": ACCOUNT });
    world.ask("GetForecast", 1, request).await
}

async fn renew(world: &World) {
    let mut context = world.context();
    world.module.renew(&mut context, person()).await.unwrap();
}

fn minor(answer: &Value, day: usize, field: &str) -> String {
    let value = &answer["days"][day][field]["minorUnits"];
    value.as_str().unwrap_or("0").to_owned()
}

// Verifies: INS-042, INS-045.
// Example: INS-045/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_example_is_forecast_to_the_cent_and_warns_once_a_week() {
    let world = example().await;
    world.synced(spending()).await;
    assert_eq!(world.events("balanceWarning"), "1");
    let answer = forecast(&world).await.unwrap();
    assert_eq!(answer["days"].as_array().unwrap().len(), 30);
    assert_eq!(answer["incomplete"], Value::Null, "{answer}");
    assert_eq!(minor(&answer, 3, "expected"), "260000");
    assert_eq!(answer["days"][4]["date"], "2026-12-20");
    assert_eq!(minor(&answer, 4, "expected"), "0");
    assert_eq!(minor(&answer, 4, "low"), "-11449");
    assert_eq!(minor(&answer, 4, "high"), "11449");
    assert_eq!(
        world.one("SELECT for_date FROM insight.warning"),
        "2026-12-20"
    );
    at(&world, "2026-12-16");
    renew(&world).await;
    assert_eq!(world.events("balanceWarning"), "1");
    assert_eq!(world.one("SELECT count(*) FROM insight.forecast"), "2");
    // The database holds the seven days, not only the job.
    let again = world.as_module(&format!(
        "INSERT INTO insight.warning (party_id, account_id, sent_on, for_date, consent_no)
         VALUES ('{PERSON}', '{ACCOUNT}', '2026-12-21', '2026-12-25', 0)"
    ));
    let said = again.unwrap_err();
    assert!(
        said.contains("one warning for an account in seven days"),
        "{said}"
    );
}

// Verifies: INS-043.
// Example: INS-043/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_source_that_is_silent_slow_or_wrong_marks_the_forecast_and_warns_nobody() {
    let world = example().await;
    let world = world.changed(|s| {
        s.low_balance = vec![xaf(50_000)];
        s.answer_within = Duration::from_millis(100);
    });
    world.others.said().silent_sources = vec![Source::Lending];
    world.others.said().slow_sources = vec![Source::Bills];
    world.synced(spending()).await;
    let answer = forecast(&world).await.unwrap();
    assert_eq!(answer["incomplete"], true);
    assert_eq!(answer["missing"], json!(["bills", "lending"]));
    // An item of another person is not counted, and its source is not believed.
    {
        let mut said = world.others.said();
        said.silent_sources.clear();
        said.slow_sources.clear();
        said.upcoming[0].party = other();
    }
    renew(&world).await;
    let answer = forecast(&world).await.unwrap();
    assert_eq!(answer["missing"], json!(["lending"]));
    assert_eq!(minor(&answer, 4, "expected"), "250000");
    // An old balance.
    {
        let mut said = world.others.said();
        said.upcoming[0].party = person();
        said.accounts = Some(vec![OwnAccount {
            id: ACCOUNT.to_owned(),
            holding: Holding::Wallet,
            balance: Some(Balance {
                amount: xaf(300_000),
                current: false,
            }),
        }]);
    }
    renew(&world).await;
    assert_eq!(
        forecast(&world).await.unwrap()["missing"],
        json!(["balance"])
    );
    assert_eq!(world.events("balanceWarning"), "0");
    // No balance: the last stored forecast, marked old.
    world.others.said().accounts = Some(vec![OwnAccount {
        id: ACCOUNT.to_owned(),
        holding: Holding::Wallet,
        balance: None,
    }]);
    let old = forecast(&world).await.unwrap();
    assert_eq!(old["missing"], json!(["balance"]));
    assert_eq!(minor(&old, 4, "expected"), "0");
    world.others.said().accounts = None;
    assert_eq!(forecast(&world).await.unwrap()["incomplete"], true);
}

// Verifies: INS-044, INS-007.
#[tokio::test(flavor = "multi_thread")]
async fn short_history_says_from_when_and_another_account_does_not_exist() {
    let world = World::new().await;
    world.others.said().accounts = Some(vec![account(ACCOUNT, 1_000)]);
    world.synced(vec![entry(1, 100, "2026-12-05")]).await;
    let answer = forecast(&world).await.unwrap();
    assert_eq!(answer["availableFrom"], "2027-01-04");
    assert_eq!(answer["days"], Value::Null);
    let foreign = json!({ "accountId": "wal_01jv000000e00800000000000g" });
    let done = world.ask("GetForecast", 1, foreign).await;
    assert_eq!(done, Err("WLT-0004".to_owned()));
    // Accounts silent and nothing stored: no figure is made up.
    world.others.said().accounts = None;
    assert!(forecast(&world).await.is_err());
}

// Verifies: INS-001, INS-003.
#[tokio::test(flavor = "multi_thread")]
async fn a_forecast_while_the_consent_ends_stores_nothing_and_the_end_deletes_all() {
    let world = example().await;
    world.synced(spending()).await;
    assert_eq!(world.one("SELECT count(*) FROM insight.forecast"), "1");
    world.one("ALTER TABLE insight.forecast DISABLE TRIGGER USER; DELETE FROM insight.forecast; ALTER TABLE insight.forecast ENABLE TRIGGER USER");
    world.others.said().ends_at = Some(Source::Lending);
    let done = forecast(&world).await;
    assert_eq!(done, Err("WLT-2350".to_owned()));
    let mut context = world.context();
    world.others.said().consent = Some(crate::others::yes(crate::others::RECORD));
    assert!(world.module.renew(&mut context, person()).await.is_err());
    assert_eq!(world.one("SELECT count(*) FROM insight.forecast"), "0");
    world
        .module
        .consent_ended(&mut context, person(), None)
        .await
        .unwrap();
    for table in ["forecast", "warning", "recurring", "entry"] {
        let left = world.one(&format!("SELECT count(*) FROM insight.{table}"));
        assert_eq!(left, "0", "{table}");
    }
    let late = world.as_module(&format!(
        "INSERT INTO insight.warning (party_id, account_id, sent_on, for_date, consent_no)
         VALUES ('{PERSON}', '{ACCOUNT}', '2027-01-21', '2027-01-25', 0)"
    ));
    crate::world::no_consent(late);
}

fn monthly(n: u32, amount: i64, day: &str) -> Entry {
    Entry {
        counterparty: Some(Counterparty::Outside("stream".to_owned())),
        ..entry(n, amount, day)
    }
}

async fn subscriber() -> World {
    let world = World::new().await;
    world
        .synced(vec![
            monthly(1, 9_900, "2026-10-03"),
            monthly(2, 9_900, "2026-11-04"),
            monthly(3, 9_900, "2026-12-03"),
        ])
        .await;
    world
}

async fn listed(world: &World) -> Value {
    let answer = world.ask("ListRecurring", 1, json!({})).await.unwrap();
    answer["recurring"][0].clone()
}

// Verifies: INS-040, INS-041.
// Example: INS-041/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_recurring_payment_is_found_and_a_higher_price_is_told_once() {
    let world = subscriber().await;
    let series = listed(&world).await;
    assert_eq!(series["intervalDays"], 30);
    assert_eq!(series["nextDate"], "2027-01-03");
    assert_eq!(series["state"], "INSIGHT_RECURRING_STATE_DETECTED");
    at(&world, "2027-01-03");
    world.synced(vec![monthly(4, 12_000, "2027-01-03")]).await;
    assert_eq!(world.events("priceIncreased"), "1");
    let series = listed(&world).await;
    assert_eq!(series["usualAmount"]["minorUnits"], "12000");
    // The same entry again, and a rise of one percent.
    at(&world, "2027-02-03");
    world
        .synced(vec![
            monthly(4, 12_000, "2027-01-03"),
            monthly(5, 12_120, "2027-02-03"),
        ])
        .await;
    assert_eq!(world.events("priceIncreased"), "1");
    // Two intervals without a payment.
    at(&world, "2027-04-20");
    world.others.said().accounts = Some(Vec::new());
    renew(&world).await;
    assert_eq!(
        listed(&world).await["state"],
        "INSIGHT_RECURRING_STATE_STOPPED"
    );
    world.synced(vec![monthly(6, 12_000, "2027-04-19")]).await;
    assert_eq!(
        listed(&world).await["state"],
        "INSIGHT_RECURRING_STATE_DETECTED"
    );
}

// Verifies: INS-040, INS-007.
#[tokio::test(flavor = "multi_thread")]
async fn the_customer_confirms_or_dismisses_the_own_payment_and_dismissed_stays() {
    let world = subscriber().await;
    let id = listed(&world).await["id"].as_str().unwrap().to_owned();
    let dismiss = json!({ "recurringId": id, "decision": "INSIGHT_DECISION_DISMISS" });
    // Another person, with an analysis of their own, sees nothing of it.
    world.others.said().history = vec![monthly(50, 100, "2026-12-01")];
    let mut context = world.context();
    world.module.sync(&mut context, other(), 5).await.unwrap();
    let theirs = kit_contract::testing::Ask::new(
        kit_contract::Operation::find(insights::OPERATIONS, "SetRecurring").unwrap(),
        kit_contract::Caller::Customer,
    )
    .unwrap()
    .another();
    let done = world
        .call_as(&theirs, "SetRecurring", 3, dismiss.clone())
        .await;
    assert_eq!(done, Err("WLT-0004".to_owned()));
    let answer = world.ask("SetRecurring", 4, dismiss.clone()).await.unwrap();
    assert_eq!(
        answer["recurring"]["state"],
        "INSIGHT_RECURRING_STATE_DISMISSED"
    );
    assert_eq!(
        world.ask("SetRecurring", 4, dismiss.clone()).await,
        Ok(answer)
    );
    let confirm = json!({ "recurringId": id, "decision": "INSIGHT_DECISION_CONFIRM" });
    let done = world.ask("SetRecurring", 5, confirm).await;
    assert_eq!(done, Err("WLT-0006".to_owned()));
    world.others.said().history.clear();
    at(&world, "2027-01-03");
    world.synced(vec![monthly(4, 9_900, "2027-01-03")]).await;
    assert_eq!(
        world.one("SELECT string_agg(state, ',') FROM insight.recurring"),
        "dismissed"
    );
    let revive = world.as_module("UPDATE insight.recurring SET state = 'detected'");
    let said = revive.unwrap_err();
    assert!(
        said.contains("a dismissed payment stays dismissed"),
        "{said}"
    );
}

// Verifies: INS-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_recurring_payment_counts_once_as_a_known_payment_and_not_as_daily_spending() {
    let world = World::new().await;
    world.others.said().accounts = Some(vec![account(ACCOUNT, 100_000)]);
    let mut history = vec![
        monthly(201, 9_000, "2026-10-03"),
        monthly(202, 9_000, "2026-11-03"),
        monthly(203, 9_000, "2026-12-03"),
    ];
    history.push(Entry {
        counterparty: None,
        state: EntryState::Completed,
        ..entry(204, 4_200, "2026-11-10")
    });
    world.synced(history).await;
    // 4,200 over the 73 days since 3 October is 57.53 a day; the subscription is not in it.
    let answer = forecast(&world).await.unwrap();
    assert_eq!(minor(&answer, 0, "expected"), "99942");
    let due = 18; // 3 January is 19 days ahead.
    assert_eq!(minor(&answer, due, "expected"), "89907");
    // A source that names it does not make it count twice.
    let mut named = rent("2027-01-03");
    named.amount = xaf(9_000);
    named.counterparty = Some(Counterparty::Outside("stream".to_owned()));
    world.others.said().upcoming = vec![named];
    let answer = forecast(&world).await.unwrap();
    assert_eq!(minor(&answer, due, "expected"), "89907");
}

// Verifies: INS-046.
#[tokio::test(flavor = "multi_thread")]
async fn a_forecast_is_compared_with_the_real_balance_and_staff_hear_of_a_large_error() {
    let world = example().await;
    world.synced(spending()).await;
    at(&world, "2026-12-22");
    // Forecast for that day: 300,000 - 250,000 - 7 days of 100.00 = -20,000.
    world.others.said().accounts = Some(vec![account(ACCOUNT, -20_000)]);
    renew(&world).await;
    let mut context = world.context();
    let told = world.module.check_forecasts(&mut context).await.unwrap();
    assert_eq!(told, 0);
    let real = "SELECT actual_7 FROM insight.forecast WHERE made_on = '2026-12-15'";
    assert_eq!(world.one(real), "-20000");
    world.one(
        "ALTER TABLE insight.forecast DISABLE TRIGGER USER;
        UPDATE insight.forecast SET actual_7 = 100000 WHERE made_on = '2026-12-15';
        ALTER TABLE insight.forecast ENABLE TRIGGER USER",
    );
    let told = world.module.check_forecasts(&mut context).await.unwrap();
    assert_eq!(told, 1);
    assert_eq!(world.others.said().forecasts_off, vec![xaf(120_000)]);
}

// Verifies: INS-045.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_renewal_that_stops_at_any_step_stores_one_forecast_and_warns_once() {
    let mut died = 0;
    for step in 0.. {
        let world = example().await;
        let history = spending();
        world.others.said().accounts = None;
        world.synced(history).await;
        world.others.said().accounts = Some(vec![account(ACCOUNT, 300_000)]);
        let watched = mortal(&world, step);
        let first = tokio::spawn(async move { renew(&watched).await });
        let lived = first.await.is_ok();
        renew(&world).await;
        assert_eq!(world.events("balanceWarning"), "1", "step {step}");
        assert_eq!(
            world.one("SELECT count(*) FROM insight.forecast"),
            "1",
            "step {step}"
        );
        if lived {
            break;
        }
        died += 1;
    }
    assert!(died > 0, "the renewal has no boundary");
}
