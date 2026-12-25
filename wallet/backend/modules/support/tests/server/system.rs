// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Disputes that the system opens or follows: events that come again, late or unknown.

use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::testing::admitted;
use kit_contract::{Caller, Token};
use kit_ids::{Instant, PartyId};
use serde_json::json;
use support::{SupportApi, SupportError, op};

use crate::calls::own;
use crate::disputes::mov;
use crate::world::{CUSTOMER, PERSON, World, admit, code, request, write};

const ALL: &str = "SELECT coalesce(string_agg(concat_ws(' ', source, kind, state, result,
    prepared_result, card_dispute_ref), ',' ORDER BY created_at), '') FROM support.dispute";

// Verifies: SUP-071.
// Example: SUP-071/a.
// Example: SUP-071/b.
#[tokio::test]
async fn taken_money_opens_one_dispute_with_a_reversal_prepared() {
    let world = World::new().await;
    let mut context = world.context();
    let module = &world.module;
    world.stub.state().dispute.movement.pending = true;
    own(
        world.open(CUSTOMER, 1, 1, "failed_but_charged").await,
        SupportError::OutcomeStillUnknown,
    );
    // Released by the engine, or unknown to `movement`: nothing is opened.
    world.stub.state().dispute.unpaid = false;
    module.money_taken(&mut context, mov(1)).await.unwrap();
    world.stub.state().dispute.unpaid = true;
    module.money_taken(&mut context, mov(2)).await.unwrap();
    assert_eq!(world.number(ALL), "");
    for _ in 0..2 {
        module.money_taken(&mut context, mov(1)).await.unwrap();
    }
    assert_eq!(
        world.number(ALL),
        "system failed_but_charged collecting reversal"
    );
    world.work().await;
    assert_eq!(world.told_of("number_and_date"), 1);
    // Also after it is closed, the same event opens nothing.
    world.set(
        "dispute",
        "UPDATE support.dispute SET state = 'closed', result = 'withdrawn', closed_at = now()",
    );
    module.money_taken(&mut context, mov(1)).await.unwrap();
    assert_eq!(world.number("SELECT count(*) FROM support.dispute"), "1");
}

// Verifies: SUP-072.
// Example: SUP-072/a.
#[tokio::test]
async fn a_missing_token_opens_one_dispute_that_its_arrival_closes() {
    let world = World::new().await;
    let mut context = world.context();
    let module = &world.module;
    for _ in 0..2 {
        module.token_missing(&mut context, mov(1)).await.unwrap();
    }
    world.work().await;
    assert_eq!(world.told_of("number_and_date"), 1);
    let steps = world.stub.state().dispute.protected.clone();
    assert_eq!(steps[0].step, code("keep_asking"));
    module.token_ready(&mut context, mov(3)).await.unwrap();
    for _ in 0..2 {
        module.token_ready(&mut context, mov(1)).await.unwrap();
    }
    assert_eq!(world.number(ALL), "system not_delivered closed delivered");
    assert_eq!(world.money(), "");
}

// Verifies: SUP-073.
#[tokio::test]
async fn cash_at_an_agent_waits_for_the_records_of_both_sides() {
    let world = World::new().await;
    world.stub.state().dispute.movement.at_agent = true;
    world.open(CUSTOMER, 1, 1, "wrong_amount").await.unwrap();
    // The date of answer is a new one, so that time alone does not end the waiting here.
    world.set(
        "dispute",
        "UPDATE support.dispute SET due_at = now() + interval '5 days'",
    );
    world.work().await;
    assert_eq!(
        world.number("SELECT state FROM support.dispute"),
        "collecting"
    );
    world.stub.state().dispute.records = vec![
        "approval",
        "customer_device",
        "agent_device",
        "customer_report",
        "agent_report",
        "float_entry",
        "location",
    ];
    world.work().await;
    assert_eq!(
        world.number("SELECT state FROM support.dispute"),
        "deciding"
    );
    let kept = "SELECT count(*) FROM support.dispute_evidence";
    assert_eq!(world.number(kept), "7");
}

// Verifies: SUP-074.
// Example: SUP-074/a.
#[tokio::test]
async fn a_card_dispute_is_made_once_and_followed_without_a_result() {
    let world = World::new().await;
    let mut context = world.context();
    let module = &world.module;
    let card = Token::parse("card-77").unwrap();
    let kind = code("goods_or_service");
    for _ in 0..2 {
        module
            .card_dispute_raised(&mut context, &card, mov(1), &kind)
            .await
            .unwrap();
    }
    let unknown = Token::parse("card-99").unwrap();
    let won = code("won");
    for reference in [&card, &card, &unknown] {
        module
            .card_dispute_changed(&mut context, reference, &won)
            .await
            .unwrap();
    }
    assert_eq!(
        world.number(ALL),
        "card goods_or_service collecting card-77"
    );
    let noted = "SELECT count(*) FROM support.case_step WHERE step = 'card_changed'";
    assert_eq!(world.number(noted), "1");
    // Where the customer has one open already, the card dispute follows that one.
    module.token_missing(&mut context, mov(3)).await.unwrap();
    let other = Token::parse("card-78").unwrap();
    module
        .card_dispute_raised(&mut context, &other, mov(3), &kind)
        .await
        .unwrap();
    assert_eq!(world.number("SELECT count(*) FROM support.dispute"), "2");
    let linked = "SELECT kind FROM support.dispute WHERE card_dispute_ref = 'card-78'";
    assert_eq!(world.number(linked), "not_delivered");
}

// Verifies: SUP-075.
#[tokio::test]
async fn a_dispute_past_its_time_is_raised_once_and_stays_open() {
    let world = World::new().await;
    world.open(CUSTOMER, 1, 1, "twice").await.unwrap();
    for _ in 0..3 {
        world.work().await;
    }
    assert_eq!(world.told_of("new_date"), 1);
    let notices = world.stub.state().dispute.notices.clone();
    assert_eq!(notices[0].authority.as_deref(), Some("The ombudsman"));
    let items = world.stub.state().items.clone();
    let head = items
        .iter()
        .find(|i| i.reason_code == code("dispute_overdue"))
        .unwrap();
    assert_eq!(head.priority.code(), "critical");
    let later = "SELECT new_due_at > due_at AND state <> 'closed' FROM support.dispute";
    assert_eq!(world.number(later), "t");
    let why =
        world.refusal("UPDATE support.dispute SET new_due_at = new_due_at + interval '1 day'");
    assert!(why.contains("WC003"), "{why}");
}

// Verifies: SUP-051, SUP-087, SUP-090.
#[tokio::test]
async fn disputes_stand_beside_complaints_in_lists_closure_and_the_rate() {
    let world = World::new().await;
    world.stub.state().settings.case_rate = 1;
    let complaint = world.complaint().await;
    let dispute = world
        .open(CUSTOMER, 1, 1, "twice")
        .await
        .unwrap()
        .dispute_id;
    world
        .complain(CUSTOMER, 2, "service", "Slow")
        .await
        .unwrap();
    let grouped = "SELECT concat_ws(' ',
        (SELECT count(*) FROM support.dispute WHERE queue_item LIKE 'rate:%'),
        (SELECT count(*) FROM support.complaint WHERE queue_item LIKE 'rate:%'))";
    assert_eq!(world.number(grouped), "1 1");
    let mut context = world.context();
    let asked = request::<op::ListOwnCases>(&json!({}));
    let admitted = admit::<op::ListOwnCases>(CUSTOMER, 1);
    let listed = world.module.list_own_cases(&mut context, &admitted, asked);
    let cases = listed.await.unwrap().cases;
    let ids: Vec<String> = cases.iter().map(|c| c.case_id.to_string()).collect();
    assert_eq!(ids.len(), 3);
    assert!(ids.contains(&dispute.to_string()) && ids.contains(&complaint.to_string()));
    let ask = admitted_closure();
    let party = PartyId::parse(PERSON).unwrap();
    let asked = closure::ListObligationsRequest { party_id: party };
    let owed = world.module.list_obligations(&mut context, &ask, asked);
    let owed = owed.await.unwrap().obligations;
    assert_eq!(owed.len(), 3);
    let open = world
        .module
        .open_disputes(&mut context, party)
        .await
        .unwrap();
    assert_eq!(open, [(dispute, mov(1))]);
}

// Verifies: SUP-086.
#[tokio::test]
async fn a_dispute_is_deleted_only_closed_paid_and_without_a_hold() {
    let world = World::new().await;
    let id = world
        .open(CUSTOMER, 1, 1, "not_me")
        .await
        .unwrap()
        .dispute_id;
    world.work().await;
    let mut context = world.context();
    let module = &world.module;
    assert!(!module.delete_dispute(&mut context, id).await.unwrap());
    let asked = json!({"disputeId": id.to_string()});
    let asked = request::<op::WithdrawDispute>(&asked);
    write!(world, WithdrawDispute, withdraw_dispute, CUSTOMER, 2, asked).unwrap();
    // The credit by rule is booked and not yet taken back.
    assert!(!module.delete_dispute(&mut context, id).await.unwrap());
    world.work().await;
    world.stub.state().hold = None;
    assert!(!module.delete_dispute(&mut context, id).await.unwrap());
    world.stub.state().hold = Some(false);
    let later = Instant::parse("2099-01-01T00:00:00.000Z").unwrap();
    let due = module.expired_disputes(&mut context, later, None, 10).await;
    assert_eq!(due.unwrap()[0].0, id);
    for _ in 0..2 {
        assert!(module.delete_dispute(&mut context, id).await.unwrap());
    }
    let left = "SELECT (SELECT count(*) FROM support.dispute)
        + (SELECT count(*) FROM support.dispute_evidence)
        + (SELECT count(*) FROM support.case_step) + (SELECT count(*) FROM support.case_statement)
        + (SELECT count(*) FROM support.request WHERE answer IS NOT NULL)";
    assert_eq!(world.number(left), "0");
}

fn admitted_closure() -> kit_contract::Admitted<closure::op::ListObligations> {
    admitted::<closure::op::ListObligations>(Caller::System).unwrap()
}
