// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that goes back: only with the yes of its holder, once, and never more than came.

#![allow(
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at a broken world"
)]

use kit_contract::{Halted, Wire};
use kit_ids::{MovementId, QuoteId};
use serde_json::{Value, json};
use transfers::*;

use crate::requests::{answer, asking, by, create, in_tx, later, moved, world};
use crate::world::*;

const RECEIVED: &str = "mov_01m8qedc00e008000000000001";

/// The other person has paid me ETB 80.00.
pub(crate) async fn paid() -> World {
    let world = world().await;
    let mut sender = world.around.state().people[1].clone();
    NEWCOMER.clone_into(&mut sender.party_id);
    sender.wallet = world
        .around
        .state()
        .wallets
        .iter()
        .find(|w| w.owner == NEWCOMER)
        .cloned();
    world.around.state().people.push(sender);
    let id = create(&world, 1, asking(2, 8_000)).await.unwrap();
    let quote = answer(&world, 2, &id, "PAY").await.unwrap().quote.unwrap();
    moved(&world, quote.quote_id, 1, "completed").await;
    // I have seen the name of the person before.
    let asked = json!({"receiver": {"payeeId": payee_id(2)}, "name": "Abeba Bekele"});
    world.check(900, asked).await.unwrap();
    world
}

pub(crate) async fn recall(world: &World, other: bool, key: u32) -> Result<TransferRecall, String> {
    let mut context = world.context();
    let admitted = by::<op::RequestRecall>(other, key);
    let body = json!({"movementId": RECEIVED, "reason": "wrong_person"});
    let done = world
        .module
        .request_recall(&mut context, &admitted, request(body))
        .await;
    done.map(|d| d.recall)
        .map_err(|halt| code::<(), Halted>(Err(halt.into())))
}

async fn reply(
    world: &World,
    other: bool,
    key: u32,
    id: &str,
    accept: bool,
) -> Result<Option<TransferQuote>, String> {
    let mut context = world.context();
    let admitted = by::<op::AnswerRecall>(other, key);
    let body = json!({"recallId": id, "accept": accept});
    let done = world
        .module
        .answer_recall(&mut context, &admitted, request(body))
        .await;
    done.map(|d| d.quote)
        .map_err(|halt| code::<(), Halted>(Err(halt.into())))
}

/// I send money back that I got.
pub(crate) async fn send_back(world: &World, key: u32, amount: i64) -> Result<QuoteId, String> {
    let mut context = world.context();
    let admitted = by::<op::Prepare>(false, key);
    let body = json!({"source": {"walletId": wallet_id(1)},
        "amount": birr(amount).write(), "returnOf": RECEIVED});
    let done = world
        .module
        .prepare(&mut context, &admitted, request(body))
        .await;
    done.map(|d| d.quote.quote_id)
        .map_err(|halt| code::<(), Halted>(Err(halt.into())))
}

fn state(world: &World) -> String {
    world.db.ask("SELECT state FROM transfer.recall")
}

// Verifies: TRF-073, TRF-074.
// Example: TRF-073/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_recall_moves_money_only_when_its_holder_approves() {
    let world = paid().await;
    // The receiver cannot recall a payment that was made to me.
    assert_eq!(recall(&world, false, 3).await.unwrap_err(), "WLT-0004");
    let asked = recall(&world, true, 4).await.unwrap();
    assert!(!asked.certain);
    assert_eq!(recall(&world, true, 4).await.unwrap().id, asked.id);
    assert_eq!(recall(&world, true, 5).await.unwrap_err(), "WLT-1841");
    let id = asked.id.as_str();
    // The sender does not answer it.
    assert_eq!(
        reply(&world, true, 6, id, true).await.err().unwrap(),
        "WLT-0004"
    );

    let quote = reply(&world, false, 7, id, true).await.unwrap().unwrap();
    assert_eq!(quote.amount, birr(8_000));
    let again = reply(&world, false, 7, id, true).await.unwrap().unwrap();
    assert_eq!(again.quote_id, quote.quote_id);
    assert_eq!(state(&world), "asked");
    for statement in [
        "UPDATE transfer.recall SET state = 'accepted'",
        "UPDATE transfer.recall SET state = 'no_answer'",
        "UPDATE transfer.recall SET return_quote_id = NULL",
        "DELETE FROM transfer.recall",
    ] {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
    assert_eq!(
        reply(&world, false, 9, id, true).await.err().unwrap(),
        "WLT-1841"
    );
    assert_eq!(
        reply(&world, false, 10, id, false).await.err().unwrap(),
        "WLT-1841"
    );
    moved(&world, quote.quote_id, 2, "completed").await;
    moved(&world, quote.quote_id, 2, "completed").await;
    assert_eq!(state(&world), "accepted");
    let told = world.db.ask(
        "SELECT count(*) || ' ' || count(*) FILTER \
         (WHERE o.data::jsonb->>'partyId' = r.requester_party_id) \
         FROM transfer.kit_outbox AS o JOIN transfer.recall AS r ON r.id::text = o.subject",
    );
    assert_eq!(
        told, "2 2",
        "each change of the recall, to the one who asked"
    );
    assert_eq!(send_back(&world, 11, 1).await.unwrap_err(), "WLT-1840");
}

// Verifies: TRF-073, TRF-075.
// Example: TRF-075/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_recall_ends_with_its_times() {
    let world = paid().await;
    let aged = |days: u32| {
        world.owner(&format!(
            "ALTER TABLE transfer.completed DISABLE TRIGGER ALL; \
             UPDATE transfer.completed SET completed_at = now() - interval '{days} days'; \
             ALTER TABLE transfer.completed ENABLE TRIGGER ALL"
        ));
    };
    aged(31);
    assert_eq!(recall(&world, true, 3).await.unwrap_err(), "WLT-1841");
    aged(29);
    let asked = recall(&world, true, 4).await.unwrap();
    let id = asked.id.as_str();
    let mut context = world.context();
    world.module.lapse_recalls(&mut context, 10).await.unwrap();
    assert_eq!(state(&world), "asked");
    later(
        &world,
        "UPDATE transfer.recall SET answer_due_at = now() - interval '1 s'",
    );
    world.module.lapse_recalls(&mut context, 10).await.unwrap();
    assert_eq!(state(&world), "no_answer");
    assert_eq!(
        reply(&world, false, 5, id, false).await.err().unwrap(),
        "WLT-1841"
    );
    let quote = reply(&world, false, 6, id, true).await.unwrap().unwrap();
    moved(&world, quote.quote_id, 2, "completed").await;
    assert_eq!(state(&world), "accepted");
    let body = json!({ "recallId": id });
    let done = in_tx!(world, escalate_recall, EscalateRecall, true, 7, body);
    assert_eq!(done.unwrap_err(), "WLT-1841");
}

/// A payment to another bank that is prepared.
pub(crate) async fn prepared_out() -> (World, TransferQuote) {
    let world = World::new().await;
    world.instant(1, true).await;
    let account = json!({"bankCode": "BANKA", "number": "100200301"});
    let mut body = payment(json!({ "bankAccount": account }), 500);
    body["name"] = json!("Abeb Bekele");
    let check = world.check(2, body.clone()).await.unwrap().check.check_id;
    body["acceptedCheckId"] = json!(check.as_str());
    let quote = world.prepare(3, body).await.unwrap().quote;
    assert_eq!(quote.movement_type.as_str(), "instant_out");
    (world, quote)
}

// Verifies: TRF-073.
// Example: TRF-073/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_that_left_is_recalled_once_through_the_network() {
    let (world, quote) = prepared_out().await;
    // Not completed yet.
    moved(&world, quote.quote_id, 1, "created").await;
    assert_eq!(recall(&world, false, 4).await.unwrap_err(), "WLT-1841");
    moved(&world, quote.quote_id, 1, "completed").await;
    world.owner(
        "ALTER TABLE transfer.completed DISABLE TRIGGER USER; \
         UPDATE transfer.completed SET completed_at = completed_at - interval '401 days'; \
         ALTER TABLE transfer.completed ENABLE TRIGGER USER",
    );
    assert_eq!(recall(&world, false, 5).await.unwrap_err(), "WLT-1841");
    world.owner(
        "ALTER TABLE transfer.completed DISABLE TRIGGER USER; \
         UPDATE transfer.completed SET completed_at = completed_at + interval '401 days'; \
         ALTER TABLE transfer.completed ENABLE TRIGGER USER",
    );
    world.around.state().network_down = true;
    let first = recall(&world, false, 6).await.unwrap();
    assert_eq!(recall(&world, false, 6).await.unwrap().id, first.id);
    assert_eq!(recall(&world, false, 7).await.unwrap_err(), "WLT-1841");
    assert_eq!(world.count("recall_sent"), 0);
    world.around.state().network_down = false;
    let mut context = world.context();
    let module = &world.module;
    let last = module.send_network_recalls(&mut context, None, 10).await;
    let last = last.unwrap().unwrap();
    let end = module
        .send_network_recalls(&mut context, Some(&last), 10)
        .await;
    assert_eq!((end.unwrap(), world.count("recall_sent")), (None, 1));
    // One that never left is no payment to recall.
    let forged = world.as_module(&format!(
        "INSERT INTO transfer.recall (id, movement_id, requester_party_id, reason_code, \
         answer_due_at) VALUES (gen_random_uuid(), 'mov_01m8qedc00e008000000000099', \
         '{BOB}', 'wrong_person', now())"
    ));
    assert!(forged.contains("not a payment of this person"), "{forged}");
    assert_ne!(world.as_module("DELETE FROM transfer.recall_sent"), "");
}

// Verifies: TRF-070.
// Example: TRF-070/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn not_more_goes_back_than_came() {
    let world = paid().await;
    let first = send_back(&world, 3, 5_000).await.unwrap();
    assert_eq!(send_back(&world, 4, 3_001).await.unwrap_err(), "WLT-1840");
    let movement = MovementId::parse("mov_01m8qedc00e008000000000002").unwrap();
    let mut context = world.context();
    let module = &world.module;
    module
        .movement_failed(&mut context, first, movement)
        .await
        .unwrap();
    let second = send_back(&world, 5, 8_000).await.unwrap();
    assert_eq!(send_back(&world, 6, 1).await.unwrap_err(), "WLT-1840");
    let forced = format!(
        "INSERT INTO transfer.money_back (quote_id, origin_movement_id, expires_at) \
         SELECT quote_id, '{RECEIVED}', now() FROM transfer.prepared \
         WHERE quote_id <> '{second}' AND party_id = '{ME}' LIMIT 1"
    );
    for statement in [
        forced.as_str(),
        "UPDATE transfer.money_back SET released = false",
        "DELETE FROM transfer.money_back",
    ] {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
}

// Verifies: TRF-071, TRF-072 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_person_blocks_and_chooses_who_finds_them() {
    let world = world().await;
    let block = json!({ "partyId": NEWCOMER });
    let done: Result<Value, String> =
        in_tx!(world, block_sender, BlockSender, false, 1, block.clone());
    done.unwrap();
    in_tx!(world, block_sender, BlockSender, false, 2, block.clone()).unwrap();
    assert_eq!(world.count("sender_block"), 1);
    in_tx!(world, unblock_sender, UnblockSender, false, 3, block).unwrap();
    assert_eq!(world.count("sender_block"), 0);
    let choice = json!({"findableBy": "TRANSFER_FINDABLE_NOBODY"});
    in_tx!(world, set_findable, SetFindable, false, 4, choice).unwrap();
    let stored = world.db.ask("SELECT findable_by FROM transfer.preference");
    assert_eq!(stored, "nobody");
}

// Verifies: TRF-074 (F).
#[tokio::test(flavor = "multi_thread")]
async fn of_two_answers_at_once_one_counts() {
    let world = paid().await;
    let asked = recall(&world, true, 3).await.unwrap();
    let id = asked.id.as_str();
    let (yes, no) = tokio::join!(
        reply(&world, false, 4, id, true),
        reply(&world, false, 5, id, false)
    );
    assert_ne!(yes.is_ok(), no.is_ok());
    let expected = if no.is_ok() { "refused" } else { "asked" };
    assert_eq!(state(&world), expected);
}

// Verifies: TRF-070.
// Example: TRF-070/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_way_back_names_only_the_payment_and_never_sends_more_than_came() {
    let world = paid().await;
    let mut context = world.context();
    let admitted = by::<op::Prepare>(false, 20);
    let body = json!({"source": {"walletId": wallet_id(1)}, "amount": birr(1).write(),
        "receiver": {"payeeId": payee_id(2)}, "returnOf": RECEIVED});
    let done = world
        .module
        .prepare(&mut context, &admitted, request(body))
        .await;
    assert_eq!(code(done), "WLT-0002");
    // Two returns at the same moment do not add up past what came.
    let (one, two) = tokio::join!(send_back(&world, 21, 5_000), send_back(&world, 22, 5_000));
    let lost = match (one, two) {
        (Ok(_), Err(lost)) | (Err(lost), Ok(_)) => lost,
        other => panic!("{other:?}"),
    };
    assert_eq!(lost, "WLT-1840");
    assert_eq!(world.count("money_back"), 1);
}
