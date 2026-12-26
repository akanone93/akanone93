// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Shifts, the cash book and the daily closing.

use serde_json::{Value, json};

use crate::seed;
use crate::world::{ME, World};

pub(crate) fn fix() -> Value {
    json!({"latitude": "9.0100", "longitude": "38.7600", "accuracyMetres": 10,
        "measuredAt": "2026-12-01T09:15:04.120Z", "source": "AGENT_LOCATION_SOURCE_DEVICE"})
}

pub(crate) fn etb(minor: i64) -> Value {
    json!({"currencyCode": "ETB", "minorUnits": minor.to_string()})
}

fn open(outlet: usize) -> Value {
    json!({"outletId": seed::outlet(outlet), "openingCount": [etb(2000)], "fix": fix()})
}

// Verifies: AGT-091, AGT-092, AGT-095.
// Example: AGT-092/a.
#[tokio::test]
async fn a_shift_counts_the_cash_and_a_closed_day_stays() {
    let world = World::new().await;
    world.network();
    let shift = world.agent_does("OpenShift", 1, open(1)).await.unwrap();
    let id = shift["shift"]["shiftId"].as_str().unwrap().to_owned();
    let second = world.agent_does("OpenShift", 2, open(1)).await;
    assert_eq!(second, Err("WLT-2063".to_owned()));
    world.by_hand(&[format!(
        "INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor) VALUES \
         ('{id}', '{0}', 'service_in', 500), ('{id}', '{0}', 'service_out', -800)",
        seed::outlet(1)
    )]);
    let day = json!({"outletId": seed::outlet(1), "businessDate": "2026-12-01"});
    let early = world.agent_does("CloseDay", 3, day.clone()).await;
    assert_eq!(early, Err("WLT-0006".to_owned()), "a shift is open");
    let close = json!({"shiftId": id, "closingCount": [etb(1650)]});
    let closed = world
        .agent_does("CloseShift", 4, close.clone())
        .await
        .unwrap();
    assert_eq!(closed["shift"]["expected"][0], etb(1700));
    assert_eq!(closed["shift"]["difference"][0], etb(-50));
    let again = world.agent_does("CloseShift", 4, close).await.unwrap();
    assert_eq!(again, closed);
    let first = world.agent_does("CloseDay", 5, day.clone()).await.unwrap();
    assert_eq!(first["totals"].as_array().unwrap().len(), 2);
    let repeated = world.agent_does("CloseDay", 6, day).await.unwrap();
    assert_eq!(first, repeated);
    let after = world.agent_does("OpenShift", 7, open(1)).await;
    assert_eq!(after, Err("WLT-0006".to_owned()), "the day is closed");
    // Past the module: no closed shift, day or entry changes.
    for statement in [
        "UPDATE agents.shift SET closing_minor = 1".to_owned(),
        "UPDATE agents.day_close SET receipt = '{}'".to_owned(),
        "DELETE FROM agents.cash_entry".to_owned(),
        format!(
            "INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor) \
             VALUES ('{id}', '{}', 'owner_add', 1)",
            seed::outlet(1)
        ),
    ] {
        assert!(
            world.db.psql("agents_write", &[&statement]).is_err(),
            "{statement}"
        );
    }
}

// Verifies: AGT-090, AGT-092.
#[tokio::test]
async fn an_overdue_shift_ends_without_a_count() {
    let world = World::new().await;
    world.network();
    world.by_hand(&[seed::shift_row(1, ME)]);
    world.by_hand(&["UPDATE agents.shift SET opening_minor = opening_minor".to_owned()]);
    world.by_hand(&[format!(
        "INSERT INTO agents.shift (outlet_id, party_id, device_id, opened_at, business_date) \
         VALUES ('{}', '{}', '{}', '2026-11-29T09:00:00Z', '2026-11-29')",
        seed::outlet(1),
        seed::OTHER_AGENT,
        seed::DEVICE
    )]);
    let mut context = world.context();
    world.module.tend(&mut context, 50).await.unwrap();
    world.module.tend(&mut context, 50).await.unwrap();
    let ended = world.db.ask(
        "SELECT count(*) FROM agents.shift WHERE close_state = 'unconfirmed' \
         AND closing_minor IS NULL",
    );
    assert_eq!(ended, "1");
    let told = world
        .outside
        .state()
        .calls
        .iter()
        .filter(|c| c.contains("ShiftNotCounted"))
        .count();
    assert_eq!(told, 1);
}

// Verifies: AGT-091.
// Example: AGT-091/a.
#[tokio::test]
async fn one_person_has_one_open_shift_across_outlets() {
    let world = World::new().await;
    world.network();
    world.by_hand(&[seed::shift_row(3, ME)]);
    let second = world.agent_does("OpenShift", 1, open(1)).await;
    assert_eq!(second, Err("WLT-2063".to_owned()));
}
