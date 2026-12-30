// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Suspension in the middle of a service, the end of a contract, closing a person, supervision
//! and the lists of staff.

use kit_contract::{Approval, Caller, UuidText};
use kit_ids::{OutletId, PartyId};
use serde_json::{Value, json};

use crate::cash_in::{MOVEMENT, deposit};
use crate::seed;
use crate::stage::{CUSTOMER, completed_cash_out};
use crate::world::{ME, World};

async fn tended(world: &World) {
    world.module.tend(&mut world.context(), 50).await.unwrap();
}

fn count(world: &World, what: &str) -> usize {
    let calls = world.outside.state().calls.clone();
    calls.iter().filter(|c| c.starts_with(what)).count()
}

async fn terminate(world: &World, key: u32) -> Result<Value, String> {
    let approval = [Approval::FourEyes, Approval::Reason];
    let ask = World::ask("Terminate", Caller::Staff, &approval);
    let request = json!({"agentId": ME, "reasonCode": "requested"});
    world.send(ask, "Terminate", key, request).await
}

fn state(world: &World) -> String {
    let query = format!("SELECT state FROM agents.agent WHERE party_id = '{ME}'");
    world.db.ask(&query)
}

// Verifies: AGT-114, AGT-113.
// Example: AGT-114/a.
#[tokio::test]
async fn a_suspension_stops_the_open_quote_and_keeps_the_hand_over_due() {
    let world = World::new().await;
    world.network();
    world.outside.state().customer = Some(PartyId::parse(CUSTOMER).unwrap());
    let float = seed::wallet(1).to_string();
    world.outside.state().balances.insert(float, 1_000_000);
    world.by_hand(&[seed::shift_row(1, ME)]);
    world.by_hand(&completed_cash_out(CUSTOMER));
    let quote = world
        .agent_does("PrepareCashIn", 1, deposit(500))
        .await
        .unwrap();
    let quote = UuidText::parse(quote["quote"]["quoteId"].as_str().unwrap()).unwrap();
    let mut context = world.context();
    let open = world.module.quote_stands(&mut context, quote.clone()).await;
    assert_eq!(open, Ok(true));
    world.by_hand(&[format!(
        "UPDATE agents.agent SET state = 'suspended' WHERE party_id = '{ME}'"
    )]);
    let after = world.module.quote_stands(&mut context, quote).await;
    assert_eq!(after, Ok(false));
    let again = world.agent_does("PrepareCashIn", 2, deposit(500)).await;
    assert_eq!(again, Err("WLT-2066".to_owned()));
    let handover = json!({"outletId": seed::outlet(1), "movementId": MOVEMENT,
        "identityCompared": false});
    let done = world.agent_does("ConfirmHandover", 3, handover).await;
    assert!(done.is_ok(), "{done:?}");
}

/// The agent owns one float with money.
async fn ending() -> World {
    let world = World::new().await;
    world.network();
    let float = seed::wallet(1).to_string();
    world.outside.state().balances.insert(float, 900);
    world
}

// Verifies: AGT-115.
#[tokio::test]
async fn an_end_waits_pays_once_and_never_to_a_new_account() {
    let world = ending().await;
    world.by_hand(&[seed::shift_row(1, ME)]);
    world.by_hand(&completed_cash_out(CUSTOMER));
    terminate(&world, 1).await.unwrap();
    assert_eq!(state(&world), "terminating");
    tended(&world).await;
    assert_eq!(count(&world, "pay_out"), 0, "a hand-over is open");
    let account = "UPDATE agents.agent SET payout_account_ref = \
                   'xac_01m8qedc00e008000000000002'";
    world.by_hand(&[account.to_owned()]);
    world.by_hand(&["UPDATE agents.cash_service SET handover = 'handed_over'".to_owned()]);
    tended(&world).await;
    tended(&world).await;
    assert_eq!(count(&world, "pay_out"), 0, "a new account is not paid");
    let back = account.replace("000000000002", "000000000001");
    world.by_hand(&[back]);
    world.outside.state().yes.insert("payout_fails");
    tended(&world).await;
    tended(&world).await;
    assert_eq!(
        count(&world, "pay_out"),
        1,
        "a failed payment is not repeated"
    );
    assert_eq!(state(&world), "terminating");
    let calls = world.outside.state().calls.clone();
    assert!(calls.iter().any(|c| c.contains("failed")), "{calls:?}");
    world.outside.state().yes.clear();
    // A second approval, and one payment.
    terminate(&world, 2).await.unwrap();
    for _ in 0..3 {
        tended(&world).await;
    }
    assert_eq!(count(&world, "pay_out"), 2);
    assert_eq!(state(&world), "terminated");
    let paid = "SELECT count(*) FROM agents.termination_payout WHERE state = 'paid'";
    assert_eq!(world.db.ask(paid), "1");
    let twice = "INSERT INTO agents.termination_payout (agent_row, wallet_id, approval_no, \
                 account_ref, currency, amount_minor) SELECT agent_row, wallet_id, approval_no, \
                 account_ref, currency, amount_minor FROM agents.termination_payout";
    let refused = world.as_module(twice).unwrap_err();
    assert!(refused.contains("two persons approve"), "{refused}");
    assert_eq!(
        terminate(&world, 3).await.map(|_| ()),
        Err("WLT-0006".to_owned())
    );
}

// Verifies: AGT-115.
#[tokio::test]
async fn the_own_request_to_end_pays_nothing_without_two_of_the_staff() {
    let world = ending().await;
    let request = json!({"reasonCode": "requested"});
    world.agent_does("Terminate", 1, request).await.unwrap();
    tended(&world).await;
    tended(&world).await;
    assert_eq!(count(&world, "pay_out") + count(&world, "close"), 0);
    assert_eq!(state(&world), "terminating");
    world.by_hand(&[format!(
        "INSERT INTO agents.commission (movement_id, receiver_id, outlet_id, currency, \
         gross_minor, tax_minor, net_minor, earned_on) VALUES \
         ('mov_01m8qedc00e008000000000005', '{ME}', '{}', 'ETB', 10, 0, 10, '2026-12-01')",
        seed::outlet(1)
    )]);
    let to_end = format!("UPDATE agents.agent SET state = 'terminated' WHERE party_id = '{ME}'");
    let refused = world.as_module(&to_end).unwrap_err();
    assert!(refused.contains("still open"), "{refused}");
}

// Verifies: AGT-117.
#[tokio::test]
async fn a_person_leaves_only_with_nothing_open() {
    let world = ending().await;
    let mut context = world.context();
    let me = PartyId::parse(ME).unwrap();
    let owed = world.module.obligations(&mut context, me).await.unwrap();
    let actions: Vec<&str> = owed.iter().map(|o| o.action.as_str()).collect();
    assert_eq!(actions, ["end_contract", "empty_wallet"]);
    assert_eq!(world.module.close_party(&mut context, me).await, Ok(false));
    let helper = PartyId::parse(kit_contract::testing::OTHER_PERSON).unwrap();
    assert_eq!(
        world.module.close_party(&mut context, helper).await,
        Ok(true)
    );
    assert_eq!(count(&world, "notify"), 0);
    let active = "SELECT count(*) FROM agents.assistant WHERE active";
    assert_eq!(world.db.ask(active), "0");
}

// Verifies: AGT-110, AGT-111.
#[tokio::test]
async fn what_is_above_a_threshold_opens_one_case() {
    let world = World::new().await;
    world.network();
    let outlet = OutletId::parse(&seed::outlet(1)).unwrap();
    let mut context = world.context();
    for _ in 0..3 {
        world.module.complaint(&mut context, outlet).await.unwrap();
    }
    tended(&world).await;
    assert_eq!(count(&world, "case"), 0, "not above the threshold");
    world.module.complaint(&mut context, outlet).await.unwrap();
    world.by_hand(&["UPDATE agents.agent SET approved_at = '2026-01-01T00:00:00Z'".to_owned()]);
    tended(&world).await;
    tended(&world).await;
    let calls = world.outside.state().calls.clone();
    for measure in ["complaints", "inactivity"] {
        let one = format!("case outlet {outlet} {measure}");
        let found = calls.iter().filter(|c| c.starts_with(&one)).count();
        assert_eq!(found, 1, "{measure}: {calls:?}");
    }
    // Never visited, long after the approval.
    let due = calls.iter().filter(|c| c.contains("visit due")).count();
    assert!(due >= 1, "{calls:?}");
    let ask = World::ask("ListOutlets", Caller::Staff, &[Approval::Permission]);
    let listed = world.send(ask, "ListOutlets", 1, json!({})).await.unwrap();
    assert_eq!(listed["outlets"].as_array().unwrap().len(), 3);
    let ask = World::ask("ListAgents", Caller::Staff, &[Approval::Permission]);
    let request = json!({"state": "AGENT_STATE_CHECKING"});
    let listed = world.send(ask, "ListAgents", 2, request).await.unwrap();
    assert_eq!(listed["agents"].as_array().unwrap().len(), 2);
    let ask = World::ask("ListVisits", Caller::Staff, &[Approval::Permission]);
    let request = json!({"outletId": seed::outlet(1)});
    let listed = world.send(ask, "ListVisits", 3, request).await.unwrap();
    assert_eq!(listed["visits"].as_array().unwrap().len(), 1);
}
