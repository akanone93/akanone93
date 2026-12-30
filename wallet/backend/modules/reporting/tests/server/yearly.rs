// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The yearly statement of fees, taxes and interest.

use kit_ids::{BusinessDate, PartyId};
use kit_money::{Currency, Money};
use reporting::{Alert, Fact, Total};

use crate::world::{PARTY, PARTY_TWO, World, fact};

const SET: &str = "customer_charges";

fn charge(key: &str, day: &str, service: &str, party: &str, amount: i64) -> Fact {
    Fact {
        party_id: Some(PartyId::parse(party).unwrap()),
        ..fact(SET, key, day, service, amount)
    }
}

/// The year begins on 30 December, when the cell began.
async fn world() -> World {
    let world = World::new().await;
    world.settings(|s| s.yearly_statement = true);
    let days = [
        (
            "2025-12-30",
            vec![charge("1", "2025-12-30", "transfer_fee", PARTY, 10)],
        ),
        (
            "2025-12-31",
            vec![
                charge("2", "2025-12-31", "transfer_fee", PARTY, 15),
                charge("3", "2025-12-31", "loan_interest", PARTY, 7),
                charge("4", "2025-12-31", "transfer_fee", PARTY_TWO, 1),
            ],
        ),
        (
            "2026-01-01",
            vec![charge("5", "2026-01-01", "transfer_fee", PARTY, 99)],
        ),
    ];
    for (day, facts) in days {
        let key = (SET.to_owned(), day.to_owned());
        world.fakes.rows.lock().unwrap().insert(key, facts);
    }
    world
}

async fn fill(world: &World, day: &str) {
    let day = BusinessDate::parse(day).unwrap();
    let mut context = world.context();
    world.module.fill(&mut context, SET, day).await.unwrap();
}

async fn send(world: &World) -> Option<u64> {
    world
        .module
        .yearly_statements(&mut world.context())
        .await
        .ok()
}

fn usd(units: i64) -> Money {
    Money::new(Currency::parse("USD").unwrap(), units)
}

// Verifies: RPT-062 (P).
#[tokio::test]
async fn each_customer_gets_one_statement_of_a_closed_year() {
    let world = world().await;
    fill(&world, "2025-12-30").await;
    assert_eq!(send(&world).await, Some(0), "the year is not over");
    fill(&world, "2025-12-31").await;
    fill(&world, "2026-01-01").await;
    // The way out stops after the first: the second goes with the next pass, the first never
    // again.
    *world.fakes.statements_left.lock().unwrap() = Some(1);
    assert_eq!(send(&world).await, None);
    *world.fakes.statements_left.lock().unwrap() = None;
    assert_eq!(send(&world).await, Some(1));
    assert_eq!(send(&world).await, Some(0));
    let sent = world.fakes.statements.lock().unwrap().clone();
    let mut lines: Vec<_> = sent
        .iter()
        .map(|one| (one.party_id.to_string(), one.year, one.lines.clone()))
        .collect();
    lines.sort_by_key(|(party, ..)| party != PARTY);
    let first = vec![
        ("loan_interest".to_owned(), usd(7)),
        ("transfer_fee".to_owned(), usd(25)),
    ];
    let second = vec![("transfer_fee".to_owned(), usd(1))];
    assert_eq!(
        lines,
        [
            (PARTY.to_owned(), 2025, first),
            (PARTY_TWO.to_owned(), 2025, second)
        ]
    );
}

// Verifies: RPT-062 (P).
#[tokio::test]
async fn nothing_leaves_while_the_sums_differ_from_the_ledger() {
    let world = world().await;
    fill(&world, "2025-12-30").await;
    fill(&world, "2025-12-31").await;
    let missing = Total {
        category: "transfer_fee".to_owned(),
        currency: Some("USD".to_owned()),
        minor_units: Some(1),
        records: 1,
    };
    world.fakes.extra.lock().unwrap().push(missing);
    assert_eq!(send(&world).await, None);
    assert!(world.fakes.statements.lock().unwrap().is_empty());
    let alerts = world.fakes.alerts.lock().unwrap().clone();
    assert!(matches!(&alerts[..], [Alert::DataDiffers { data_set, .. }] if data_set == SET));
    world.settings(|s| s.yearly_statement = false);
    assert_eq!(send(&world).await, Some(0), "the pack asks for none");
}

// Verifies: RPT-062 (P).
#[tokio::test]
async fn a_day_that_is_missing_stops_the_statements_of_its_year() {
    let world = world().await;
    fill(&world, "2025-12-29").await;
    fill(&world, "2025-12-31").await;
    assert_eq!(send(&world).await, Some(0));
    fill(&world, "2025-12-30").await;
    assert_eq!(send(&world).await, Some(2));
}
