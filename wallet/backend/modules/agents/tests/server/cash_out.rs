// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cash-out: cash is given once, only after the payment, and a dispute moves no money.

use serde_json::{Value, json};

use crate::cash_in::{MOVEMENT, ended};
use crate::seed;
use crate::shifts::{etb, fix};
use crate::stage::{CUSTOMER, completed_cash_out};
use crate::world::{ME, World};

fn confirm(identity: bool) -> Value {
    json!({"movementId": MOVEMENT, "outletId": seed::outlet(1), "identityCompared": identity})
}

pub(crate) fn at_counter(amount: i64) -> Value {
    json!({"outletId": seed::outlet(1), "customerPhone": "+251911000000",
        "payerCode": "483920", "amount": etb(amount), "fix": fix()})
}

async fn given(world: &World, key: u32, request: Value) -> Result<Value, String> {
    world.agent_does("ConfirmHandover", key, request).await
}

// Verifies: AGT-061, AGT-064, AGT-091, AGT-092.
// Example: AGT-064/a.
#[tokio::test]
async fn cash_is_given_only_after_the_payment_and_only_once() {
    let world = World::new().await;
    crate::cash_in::counter(&world);
    world.by_hand(&[format!(
        "UPDATE agents.outlet SET services = '{{cash_in,cash_out}}' WHERE outlet_id = '{}'",
        seed::outlet(1)
    )]);
    let mut values = seed::values();
    values.cash_out_id_threshold = 500;
    world.outside.state().values = Some(values);
    let quote = world
        .agent_does("PrepareCashOut", 1, at_counter(600))
        .await
        .unwrap();
    assert_eq!(
        given(&world, 2, confirm(true)).await,
        Err("WLT-2061".to_owned())
    );
    ended(&world, &quote, true).await;
    assert_eq!(
        given(&world, 3, confirm(false)).await,
        Err("WLT-0002".to_owned())
    );
    // Two confirmations at once: one gives the cash, the other is refused.
    let (one, two) = tokio::join!(
        given(&world, 4, confirm(true)),
        given(&world, 6, confirm(true))
    );
    let lost: Vec<String> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(lost, ["WLT-2061".to_owned()]);
    assert_eq!(
        given(&world, 5, confirm(true)).await,
        Err("WLT-2061".to_owned())
    );
    let drawer = "SELECT concat(count(*), ':', sum(amount_minor)) FROM agents.cash_entry";
    assert_eq!(world.db.ask(drawer), "1:-600");
    for statement in [
        "UPDATE agents.cash_service SET handover = 'awaiting'",
        "UPDATE agents.cash_service SET handover = 'resolved', cash_given = false",
        "UPDATE agents.cash_service SET handed_by = 'someone'",
        "UPDATE agents.cash_service SET amount_minor = 1",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
}

// Verifies: AGT-065, AGT-066, AGT-067.
// Example: AGT-065/a.
// Example: AGT-067/a.
#[tokio::test]
async fn an_unanswered_or_disputed_hand_over_goes_to_the_staff() {
    let world = World::new().await;
    world.network();
    world.by_hand(&[seed::shift_row(1, ME)]);
    world.by_hand(&completed_cash_out(CUSTOMER));
    let mut context = world.context();
    let late = "UPDATE agents.errand SET due_at = '2026-12-01T09:00:00Z' WHERE kind LIKE 'hand%'";
    for _ in 0..2 {
        world.by_hand(&[late.to_owned()]);
        world.module.tend(&mut context, 50).await.unwrap();
    }
    world.module.tend(&mut context, 50).await.unwrap();
    let state = "SELECT concat(handover, ':', reviewed) FROM agents.cash_service";
    assert_eq!(world.db.ask(state), "unconfirmed:t");
    assert_eq!(world.events("agent.cashHandoverQuestioned.v1"), "1");
    let calls = world.outside.state().calls.clone();
    assert_eq!(calls.iter().filter(|c| c.starts_with("review")).count(), 1);
    assert_eq!(
        calls.iter().filter(|c| c.contains("HandoverAsked")).count(),
        2
    );
    let decide = |name: &str| {
        let approval = [
            kit_contract::Approval::FourEyes,
            kit_contract::Approval::Reason,
        ];
        World::ask(name, kit_contract::Caller::Staff, &approval)
    };
    let request = json!({"movementId": MOVEMENT, "cashGiven": false, "reasonCode": "no_cash"});
    let done = world
        .send(
            decide("DecideHandOver"),
            "DecideHandOver",
            1,
            request.clone(),
        )
        .await
        .unwrap();
    assert_eq!(done["state"], json!("AGENT_HANDOVER_STATE_RESOLVED"));
    let again = world
        .send(decide("DecideHandOver"), "DecideHandOver", 2, request)
        .await;
    assert_eq!(again, Err("WLT-0006".to_owned()));
    assert_eq!(
        given(&world, 3, confirm(true)).await,
        Err("WLT-2061".to_owned())
    );
    // Staff say no cash was given: the drawer is unchanged and no money is asked to move.
    assert_eq!(world.db.ask("SELECT count(*) FROM agents.cash_entry"), "0");
    assert!(
        !world
            .outside
            .state()
            .calls
            .iter()
            .any(|c| c.starts_with("quote"))
    );
}

// Verifies: AGT-070, AGT-072, AGT-073.
// Example: AGT-073/a.
#[tokio::test]
async fn commission_accrues_once_and_is_paid_once_for_a_period() {
    let world = World::new().await;
    world.network();
    let quote = crate::cash_in::QUOTE_ROW;
    world.by_hand(&[crate::cash_in::service_row("cash_in")]);
    world.by_hand(&["UPDATE agents.cash_service SET business_date = '2026-11-30'".to_owned()]);
    world.by_hand(&[format!(
        "SELECT agents.movement_ended('{quote}', '{MOVEMENT}', true, \
         '2026-12-01T09:15:04.120Z', 600)"
    )]);
    let mut context = world.context();
    world.module.tend(&mut context, 50).await.unwrap();
    world.module.tend(&mut context, 50).await.unwrap();
    let paid = world
        .outside
        .state()
        .calls
        .iter()
        .filter(|c| c.starts_with("pay 9 "))
        .count();
    assert_eq!(paid, 1);
    let items = world
        .agent_does("GetCommission", 1, json!({}))
        .await
        .unwrap();
    assert_eq!(items["items"][0]["state"], json!("paid"));
    assert_eq!(items["items"][0]["net"], etb(9));
    // A reversal after the payout is set against later items, once.
    let movement = kit_ids::MovementId::parse(MOVEMENT).unwrap();
    for _ in 0..2 {
        world
            .module
            .movement_reversed(&mut context, movement)
            .await
            .unwrap();
    }
    let sums = "SELECT concat(count(*), ':', sum(net_minor)) FROM agents.commission";
    assert_eq!(world.db.ask(sums), "2:0");
    let twice = "UPDATE agents.commission SET payout_id = NULL";
    assert!(world.as_module(twice).is_err());
}
