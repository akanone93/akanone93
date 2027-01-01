// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rebalancing: one helper wins, done only with the movement and both confirmations.

use kit_ids::MovementId;
use serde_json::json;

use crate::cash_in::MOVEMENT;
use crate::seed;
use crate::shifts::{etb, fix};
use crate::world::World;

pub(crate) const REQUEST: &str = "00000000-0000-4000-8000-000000000001";

/// A request of the outlet of one party, accepted by another where `helper` is given.
pub(crate) fn request_rows(outlet: usize, helper: Option<usize>) -> Vec<String> {
    let mut rows = vec![format!(
        "INSERT INTO agents.rebalance (request_id, outlet_id, kind, currency, amount_minor, \
         needed_by, expires_at) VALUES ('{REQUEST}', '{}', 'need_float', 'ETB', 5000, \
         '2026-12-01T12:00:00Z', '2026-12-01T12:00:00Z')",
        seed::outlet(outlet)
    )];
    if let Some(helper) = helper {
        rows.push(format!(
            "UPDATE agents.rebalance SET state = 'accepted', helper_outlet_id = '{}'",
            seed::outlet(helper)
        ));
    }
    rows
}

// Verifies: AGT-041, AGT-042, AGT-043.
// Example: AGT-041/a.
// Example: AGT-043/a.
#[tokio::test]
async fn a_request_has_one_helper_and_ends_with_the_movement() {
    let world = World::new().await;
    world.network();
    world.by_hand(&request_rows(2, None));
    let accept = json!({"requestId": REQUEST, "outletId": seed::outlet(1)});
    let (one, two) = tokio::join!(
        world.agent_does("AcceptRequest", 1, accept.clone()),
        world.agent_does("AcceptRequest", 2, accept),
    );
    let lost: Vec<String> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(lost, ["WLT-2057".to_owned()]);
    world
        .outside
        .state()
        .balances
        .insert(seed::wallet(1).to_string(), 1_000_000);
    let transfer = json!({"outletId": seed::outlet(1), "toOutletId": seed::outlet(2),
        "amount": etb(5000), "fix": fix()});
    let quote = world
        .agent_does("PrepareFloatTransfer", 3, transfer)
        .await
        .unwrap();
    let request = json!({"requestId": REQUEST});
    world
        .agent_does("ConfirmCash", 4, request.clone())
        .await
        .unwrap();
    let state = "SELECT state FROM agents.rebalance";
    assert_eq!(world.db.ask(state), "accepted", "one side is not both");
    let mut context = world.context();
    let late = "UPDATE agents.errand SET due_at = '2026-12-01T09:00:00Z' WHERE kind LIKE 'rb_%'";
    for _ in 0..2 {
        world.by_hand(&[late.to_owned()]);
        world.module.tend(&mut context, 50).await.unwrap();
    }
    let calls = world.outside.state().calls.clone();
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.contains("RebalanceAsked"))
            .count(),
        2
    );
    assert_eq!(calls.iter().filter(|c| c.starts_with("review")).count(), 1);
    let refused = world.agent_does("CancelRequest", 5, request).await;
    assert!(refused.is_err(), "cash was said to be given");
    let quote = kit_ids::QuoteId::parse(quote["quote"]["quoteId"].as_str().unwrap()).unwrap();
    let movement = MovementId::parse(MOVEMENT).unwrap();
    world
        .module
        .service_ended(&mut context, quote, movement, true)
        .await
        .unwrap();
    assert_eq!(
        world.db.ask(state),
        "accepted",
        "the other side has not confirmed"
    );
    world.by_hand(&[
        "UPDATE agents.rebalance SET requester_confirmed = true, state = 'done'".to_owned(),
    ]);
    let reopen = "UPDATE agents.rebalance SET state = 'open'";
    assert!(world.as_module(reopen).is_err());
}

// Verifies: AGT-041.
#[tokio::test]
async fn open_requests_are_limited_and_expire() {
    let world = World::new().await;
    world.network();
    let request = json!({"outletId": seed::outlet(1), "kind": "AGENT_REQUEST_KIND_NEED_FLOAT",
        "amount": etb(5000), "neededBy": "2026-12-01T10:00:00.000Z"});
    for key in 1..=2 {
        world
            .agent_does("RequestFloat", key, request.clone())
            .await
            .unwrap();
    }
    let third = world.agent_does("RequestFloat", 3, request).await;
    assert_eq!(third, Err("WLT-2068".to_owned()));
    assert_eq!(world.events("agent.rebalanceRequested.v1"), "2");
    world.by_hand(&["UPDATE agents.rebalance SET expires_at = '2026-12-01T09:00:00Z'".to_owned()]);
    world.module.tend(&mut world.context(), 50).await.unwrap();
    let ended = "SELECT count(*) FROM agents.rebalance WHERE state = 'expired'";
    assert_eq!(world.db.ask(ended), "2");
}

// Verifies: AGT-041, AGT-043.
#[tokio::test]
async fn an_expired_request_keeps_the_trace_of_the_side_that_confirmed() {
    let world = World::new().await;
    world.network();
    world.by_hand(&request_rows(2, Some(1)));
    let request = json!({"requestId": REQUEST});
    world.agent_does("ConfirmCash", 1, request).await.unwrap();
    let back = "UPDATE agents.rebalance SET helper_confirmed = false";
    assert!(world.as_module(back).is_err());
    world.by_hand(&["UPDATE agents.rebalance SET expires_at = '2026-12-01T09:00:00Z'".to_owned()]);
    let mut context = world.context();
    for _ in 0..2 {
        world.module.tend(&mut context, 50).await.unwrap();
    }
    let state = world.db.ask("SELECT state FROM agents.rebalance");
    assert_eq!(state, "expired");
    let calls = world.outside.state().calls.clone();
    let traces: Vec<&String> = calls.iter().filter(|c| c.starts_with("review")).collect();
    assert_eq!(traces.len(), 1, "{calls:?}");
    let said = format!("helper {} confirmed=t", seed::outlet(1));
    assert!(traces[0].contains(&said), "{}", traces[0]);
    assert!(traces[0].contains("confirmed=f"), "{}", traces[0]);
}
