// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lost connections and the operator menu.

use kit_ids::OutletId;
use serde_json::{Value, json};

use crate::assisted::counter;
use crate::assisted::ussd;
use crate::cash_in::{MOVEMENT, deposit};
use crate::seed;
use crate::stage::{CUSTOMER, completed_cash_out};
use crate::world::{ME, World};

async fn at_the_counter() -> World {
    let world = counter().await;
    world.by_hand(&[seed::shift_row(1, ME)]);
    let float = seed::wallet(1).to_string();
    world.outside.state().balances.insert(float, 1_000_000);
    world
}

fn prepared(world: &World) -> String {
    world.db.ask("SELECT count(*) FROM agents.cash_service")
}

// Verifies: AGT-120, AGT-121.
#[tokio::test]
async fn a_service_exists_only_once_the_server_answered_it() {
    let world = at_the_counter().await;
    // Stored while there was no line and sent an hour later: the position is old by then.
    let mut late: Value = deposit(500);
    late["fix"]["measuredAt"] = json!("2026-12-01T08:00:00.000Z");
    let refused = world.agent_does("PrepareCashIn", 1, late).await;
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(prepared(&world), "0");
    world.outside.state().silent.insert("quote");
    let lost = world.agent_does("PrepareCashIn", 2, deposit(500)).await;
    assert!(lost.is_err(), "no answer is never a yes: {lost:?}");
    assert_eq!(prepared(&world), "0");
    world.outside.state().silent.clear();
    let first = world.agent_does("PrepareCashIn", 2, deposit(500)).await;
    let again = world.agent_does("PrepareCashIn", 2, deposit(500)).await;
    assert_eq!(first.as_ref().unwrap(), again.as_ref().unwrap());
    let other = world.agent_does("PrepareCashIn", 2, deposit(600)).await;
    assert!(other.is_err(), "another content under one key: {other:?}");
    assert_eq!(prepared(&world), "1");
}

// Verifies: AGT-122.
#[tokio::test]
async fn the_menu_shows_the_last_services_to_the_registered_number_alone() {
    let world = at_the_counter().await;
    world.by_hand(&completed_cash_out(CUSTOMER));
    world.by_hand(&["UPDATE agents.outlet SET ussd_phone_ref = 'ref-1'".to_owned()]);
    let outlet = OutletId::parse(&seed::outlet(1)).unwrap();
    let mut context = world.context();
    let menu = ussd();
    let mut values = seed::values();
    values.ussd_cash_services = true;
    world.outside.state().values = Some(values);
    world.outside.state().yes.insert("number");
    let shown = world
        .module
        .recent_services(&mut context, &menu, outlet)
        .await
        .unwrap();
    assert_eq!(shown.len(), 1);
    assert!(shown[0].completed);
    assert_eq!(shown[0].reference.unwrap().to_string(), MOVEMENT);
    world.outside.state().yes.remove("number");
    let other = world
        .module
        .recent_services(&mut context, &menu, outlet)
        .await;
    assert!(other.is_err(), "{other:?}");
}
