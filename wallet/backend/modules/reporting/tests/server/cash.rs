// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The report of cash above the thresholds of the pack.

use kit_db::Context;
use kit_ids::{BusinessDate, PartyId};
use kit_money::{Currency, Money};
use reporting::{Alert, CashReport, Fact, Fault};

use crate::world::{PARTY, PARTY_TWO, World, fact};

const DAY: &str = "2026-11-30";
const SET: &str = "cash_transactions";

fn cash(key: &str, day: &str, category: &str, party: &str, amount: i64) -> Fact {
    Fact {
        party_id: Some(PartyId::parse(party).unwrap()),
        ..fact("cash", key, day, category, amount)
    }
}

async fn world(facts: &[Fact]) -> (World, Context) {
    let world = World::new().await;
    let usd = |units| Money::new(Currency::parse("USD").unwrap(), units);
    world.settings(|s| {
        s.cash = Some(CashReport {
            thresholds: vec![(usd(1_000), usd(5_000))],
            window_days: 7,
            report_days: 2,
        });
    });
    let mut context = world.context();
    for one in facts {
        world.module.take(&mut context, one).await.unwrap();
    }
    (world, context)
}

async fn filled(world: &World, context: &mut Context) {
    let day = BusinessDate::parse(DAY).unwrap();
    world.module.fill(context, SET, day).await.unwrap();
}

const REPORTED: &str = "SELECT party_id || ' ' || category || ' ' || currency || ' ' || amount
    FROM report.fact WHERE data_set = 'cash_transactions' AND live ORDER BY 1";

// Verifies: RPT-061.
#[tokio::test]
async fn who_reaches_the_threshold_alone_or_in_several_days_is_reported() {
    let three = "pty_01jv000000e0080000000000c1";
    let four = "pty_01jv000000e0080000000000d1";
    let mut foreign = cash("8", DAY, "person_in", four, 1);
    foreign.amount = Some(Money::new(Currency::parse("XAF").unwrap(), 1));
    let (world, mut context) = world(&[
        // In and out of seven days together: exactly the threshold.
        cash("1", "2026-11-24", "person_in", PARTY, 600),
        cash("2", DAY, "person_out", PARTY, 400),
        // One day earlier it no longer counts.
        cash("3", "2026-11-23", "person_in", PARTY_TWO, 600),
        cash("4", DAY, "person_out", PARTY_TWO, 999),
        // Reached, but without cash on this day: it stands in the report of its own day.
        cash("5", "2026-11-29", "person_in", three, 5_000),
        // A business has a threshold of its own.
        cash("6", DAY, "business_in", four, 4_999),
        foreign,
    ])
    .await;
    filled(&world, &mut context).await;
    let expected = [
        format!("{PARTY} person_in USD 600"),
        format!("{PARTY} person_out USD 400"),
        format!("{four} person_in XAF 1"),
    ];
    assert_eq!(world.lines(REPORTED), expected);
}

// Verifies: RPT-061.
#[tokio::test]
async fn the_report_is_prepared_once_and_due_in_time() {
    let (world, mut context) = world(&[cash("1", DAY, "person_in", PARTY, 1_000)]).await;
    world.fakes.closed_days.lock().unwrap().push(DAY.to_owned());
    world.fakes.rows.lock().unwrap().insert(
        ("cash".to_owned(), DAY.to_owned()),
        vec![cash("1", DAY, "person_in", PARTY, 1_000)],
    );
    for _ in 0..2 {
        let pass = world.module.run_due(&mut context).await.unwrap();
        assert!(pass.faults.is_empty(), "{:?}", pass.faults);
        filled(&world, &mut context).await;
    }
    world.work().await;
    let alerts = world.fakes.alerts.lock().unwrap().clone();
    let reminded = alerts
        .iter()
        .filter(|a| **a == Alert::DueSoon(SET.to_owned()));
    assert_eq!(reminded.count(), 1);
    let due = "SELECT obligation_code || ' ' || state || ' '
        || to_char(due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI') FROM report.submission";
    assert_eq!(
        world.lines(due),
        ["cash_transactions open 2026-12-02 00:00"]
    );
    assert_eq!(world.lines("SELECT state FROM report.run"), ["ready"]);
    let line = "SELECT party_id || ' ' || category || ' ' || amount FROM report.run_line";
    assert_eq!(world.lines(line), [format!("{PARTY} person_in 1000")]);
}

// Verifies: RPT-061.
#[tokio::test]
async fn a_day_without_reportable_cash_has_no_obligation_and_no_pack_no_report() {
    let (world, mut context) = world(&[cash("1", DAY, "person_in", PARTY, 999)]).await;
    filled(&world, &mut context).await;
    assert_eq!(world.count("SELECT count(*) FROM report.submission"), 0);
    assert_eq!(world.count("SELECT count(*) FROM report.run"), 0);
    world.settings(|s| s.cash = None);
    let day = BusinessDate::parse(DAY).unwrap();
    let refused = world.module.fill(&mut context, SET, day).await;
    assert!(matches!(refused, Err(Fault::General(_))));
}
