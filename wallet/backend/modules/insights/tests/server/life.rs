// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A year of one person's money, from the consent to its end (W7-01.7).

use insights::{Counterparty, Direction, Entry, Upcoming};
use kit_ids::{CalendarDate, ConsentId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::others::{ACCOUNT, RECORD, account, entry};
use crate::world::{World, person};

const RENT: i64 = 250_000;
const SALARY: i64 = 400_000;
const SUBSCRIPTION: i64 = 9_900;

/// Every day from 1 January to 14 December 2026.
fn days() -> Vec<(u32, u32)> {
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 14];
    (1..)
        .zip(lengths)
        .flat_map(|(month, length)| (1..=length).map(move |day| (month, day)))
        .collect()
}

fn to(name: &str, of: Entry) -> Entry {
    Entry {
        counterparty: Some(Counterparty::Outside(name.to_owned())),
        ..of
    }
}

/// Daily spending of 60.00 and 140.00 by turns, the rent on the 20th, a subscription on the 3rd
/// and the salary on the 25th. In the last 90 days the daily spending has a mean of 100.00 and
/// a standard deviation of 40.00.
fn year() -> Vec<Entry> {
    let mut history = Vec::new();
    let mut n = 0;
    for (at, (month, day)) in days().into_iter().rev().enumerate() {
        let on = format!("2026-{month:02}-{day:02}");
        n += 1;
        let amount = if at % 2 == 0 { 6_000 } else { 14_000 };
        let mut spent = entry(n, amount, &on);
        spent.counterparty = None;
        history.push(spent);
        for (due, name, amount) in [(20, "landlord", RENT), (3, "stream", SUBSCRIPTION)] {
            if day == due {
                n += 1;
                history.push(to(name, entry(n, amount, &on)));
            }
        }
        if day == 25 {
            n += 1;
            let mut pay = to("employer", entry(n, SALARY, &on));
            pay.direction = Direction::In;
            history.push(pay);
        }
    }
    history.reverse();
    history
}

fn sum(history: &[Entry], way: Direction, month: Option<&str>) -> String {
    let counted = history.iter().filter(|e| {
        e.direction == way && month.is_none_or(|m| e.booked_on.to_string().starts_with(m))
    });
    let sum: i64 = counted.map(|e| e.amount.minor_units()).sum();
    sum.to_string()
}

fn minor(value: &Value) -> &str {
    value["minorUnits"].as_str().unwrap_or("0")
}

// Verifies: INS-011, INS-020, INS-040, INS-042, INS-045, INS-003.
#[tokio::test(flavor = "multi_thread")]
async fn a_year_of_entries_is_found_forecast_summed_and_forgotten() {
    let low = Money::new(Currency::parse("XAF").unwrap(), 50_000);
    let world = World::new().await.changed(|s| s.low_balance = vec![low]);
    let history = year();
    {
        let mut said = world.others.said();
        said.accounts = Some(vec![account(ACCOUNT, 300_000)]);
        said.upcoming = vec![Upcoming {
            party: person(),
            account: ACCOUNT.to_owned(),
            due: CalendarDate::parse("2026-12-20").unwrap(),
            amount: Money::new(Currency::parse("XAF").unwrap(), RENT),
            direction: Direction::Out,
            counterparty: Some(Counterparty::Outside("landlord".to_owned())),
        }];
    }
    world.synced(history.clone()).await;

    let found = world.ask("ListRecurring", 1, json!({})).await.unwrap();
    let mut next: Vec<(&str, &str)> = found["recurring"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["nextDate"].as_str().unwrap(), minor(&r["usualAmount"])))
        .collect();
    next.sort_unstable();
    assert_eq!(next, [("2026-12-20", "250000"), ("2027-01-03", "9900")]);
    assert_eq!(world.events("priceIncreased"), "0");

    let request = json!({ "accountId": ACCOUNT });
    let forecast = world.ask("GetForecast", 1, request).await.unwrap();
    let days = &forecast["days"];
    assert_eq!(minor(&days[3]["expected"]), "260000", "{forecast}");
    assert_eq!(minor(&days[4]["expected"]), "0");
    assert_eq!(minor(&days[4]["low"]), "-11449");
    assert_eq!(minor(&days[4]["high"]), "11449");
    assert_eq!(world.events("balanceWarning"), "1");

    let request = json!({ "year": 2026 });
    let summary = world.ask("GetYearSummary", 1, request).await.unwrap();
    let totals = &summary["totals"][0];
    assert_eq!(
        minor(&totals["spending"]),
        sum(&history, Direction::Out, None)
    );
    assert_eq!(minor(&totals["income"]), sum(&history, Direction::In, None));
    for month in ["2026-01", "2026-11"] {
        let request = json!({ "month": format!("{month}-01") });
        let view = world.ask("GetSpending", 1, request).await.unwrap();
        let spent = &view["currencies"][0]["spending"];
        assert_eq!(minor(spent), sum(&history, Direction::Out, Some(month)));
    }

    let mut context = world.context();
    let record = ConsentId::parse(RECORD).unwrap();
    world
        .module
        .consent_ended(&mut context, person(), Some(record))
        .await
        .unwrap();
    let tables = [
        "entry",
        "part",
        "receiver_rule",
        "budget",
        "budget_period",
        "recurring",
        "forecast",
        "warning",
        "score_view",
        "tip",
        "request",
    ];
    for table in tables {
        let left = world.one(&format!("SELECT count(*) FROM insight.{table}"));
        assert_eq!(left, "0", "{table}");
    }
    assert_eq!(world.events("resultsDeleted"), "1");
}
