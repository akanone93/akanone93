// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Callbacks: refused unless proven, stored once, in order, and never a late decision.

use connectors::ConnectorApi as _;
use connectors::{
    Alarm, ConnectorInboundAnswer, ConnectorInboundCallback, ConnectorRefusalReason,
    DeliverRequest, DeliverResponse, Reading, ReceiveCallbackRequest, ReceiveCallbackResponse,
    Settings, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Approval, Base64, Caller, Code, Hash, Module, PersonalText, UuidText};
use proofs::SeenResult;

use crate::calls::{admitted, key, pay, round, state};
use crate::signer::outcome;
use crate::sim::Mode;
use crate::world::{SENDER, START, World};

/// Lets the test read a text that the interface hides.
struct Shown;

impl kit_class::Purpose for Shown {
    fn name(&self) -> &'static str {
        "test"
    }
}

async fn ready() -> World {
    let world = World::new().await;
    world.open("net-a").await;
    world
}

fn hash_of(n: u8) -> String {
    format!("{n:02}").repeat(32)
}

fn sealed(n: u8) -> String {
    format!("c2VhbGVk{n:02}AA")
}

fn callback(name: &str, reference: &str, content: &str) -> ConnectorInboundCallback {
    ConnectorInboundCallback {
        callback_ref: Code::parse(reference).unwrap(),
        name: Code::parse(name).unwrap(),
        r#type: Code::parse("payment_network").unwrap(),
        external_message_id: None,
        request_key: None,
        external_ref: None,
        occurred_at: None,
        answer_by: None,
        content_parts: vec![PersonalText::new(content.to_owned())],
        statement: None,
    }
}

fn holds(world: &World, n: u8, reading: Reading) {
    let mut messages = world.around.sim.messages.lock().unwrap();
    messages.retain(|(k, _)| *k != sealed(n));
    messages.push((sealed(n), reading));
}

fn message(world: &World, n: u8, connector: &str, sender: &str) -> ReceiveCallbackRequest {
    let path = world.db.ask(&format!(
        "SELECT callback_path FROM connector.registration WHERE connector_id = '{connector}'"
    ));
    ReceiveCallbackRequest {
        callback_path: Code::parse(&path).unwrap(),
        sender_address: PersonalText::new(sender.to_owned()),
        sealed_parts: vec![Base64::parse(&sealed(n)).unwrap()],
        raw_hash: Hash::parse(&hash_of(n)).unwrap(),
        received_at: kit_ids::Instant::from_unix_millis(START).unwrap(),
    }
}

async fn receive(world: &World, request: ReceiveCallbackRequest) -> ReceiveCallbackResponse {
    let caller = admitted::<op::ReceiveCallback>(Module::Connectors);
    let mut ctx = world.context();
    let done = world.module.receive_callback(&mut ctx, &caller, request);
    done.await.unwrap()
}

async fn arrive(world: &World, n: u8) -> u32 {
    receive(world, message(world, n, "net-a", SENDER))
        .await
        .status
}

async fn hand(world: &World) {
    let mut ctx = world.context();
    world.module.hand_callbacks(&mut ctx, 100).await.unwrap();
}

fn count(world: &World, table: &str) -> String {
    world
        .db
        .ask(&format!("SELECT count(*) FROM connector.{table}"))
}

fn handed(world: &World) -> usize {
    world.around.book.callbacks.lock().unwrap().len()
}

// Verifies: CNX-040, CNX-041.
// Example: CNX-041/a.
#[tokio::test]
async fn a_message_that_fails_a_check_is_refused_and_leaves_only_who_when_and_why() {
    let world = ready().await;
    *world.around.settings.lock().unwrap() = Settings {
        callback_bytes: 100,
        refusal_limit: 5,
        ..Settings::default()
    };
    holds(
        &world,
        1,
        Reading::Refused(ConnectorRefusalReason::Signature),
    );
    let mut unknown = message(&world, 1, "net-a", SENDER);
    unknown.callback_path = Code::parse("aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    assert_eq!(receive(&world, unknown).await.status, 404);
    let foreign = message(&world, 1, "net-a", "198.51.100.7");
    assert_eq!(receive(&world, foreign).await.status, 401);
    let mut large = message(&world, 1, "net-a", SENDER);
    large.sealed_parts = vec![Base64::parse(&"AAAA".repeat(100)).unwrap()];
    assert_eq!(receive(&world, large).await.status, 413);
    for _ in 0..4 {
        assert_eq!(arrive(&world, 1).await, 401);
    }
    // Five refusals of this address in a minute: now it is not even read.
    holds(
        &world,
        2,
        Reading::Read(vec![callback("PaymentReceived", "1", "{}")]),
    );
    assert_eq!(arrive(&world, 2).await, 429);
    assert_eq!(arrive(&world, 2).await, 429);
    assert_eq!((count(&world, "inbound"), handed(&world)), ("0".into(), 0));
    let reasons = world.db.ask(
        "SELECT string_agg(reason || ':' || n, ' ' ORDER BY reason) FROM (SELECT reason, \
         count(*) AS n FROM connector.refusal GROUP BY reason) AS r",
    );
    assert_eq!(reasons, "address:1 signature:4 too_large:1 unread:1");
    let told = world
        .db
        .ask("SELECT count(*) FROM connector.refusal WHERE told");
    assert_eq!(told, "4", "once a minute for each reason");
}

// Verifies: CNX-042, CNX-043.
// Example: CNX-043/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_arrives_again_is_acknowledged_again_and_handed_over_once() {
    let world = ready().await;
    let one = callback("PaymentReceived", "1", "{\"name\":\"SECRET-PERSON\"}");
    holds(&world, 1, Reading::Read(vec![one.clone()]));
    let all = tokio::join!(
        arrive(&world, 1),
        arrive(&world, 1),
        arrive(&world, 1),
        arrive(&world, 1),
        arrive(&world, 1)
    );
    assert_eq!(all, (200, 200, 200, 200, 200));
    assert_eq!(count(&world, "inbound"), "1");
    assert_eq!(
        handed(&world),
        0,
        "acknowledged when stored, handed over after"
    );
    hand(&world).await;
    assert_eq!(arrive(&world, 1).await, 200);
    hand(&world).await;
    assert_eq!(handed(&world), 1);
    // Nothing of the content is kept, and the sealed original is gone (CNX-085).
    let left = "SELECT count(*) FROM connector.inbound AS i \
                WHERE i::text LIKE '%SECRET%' OR i.sealed IS NOT NULL";
    assert_eq!(world.db.ask(left), "0");
    // The same message ID with other content.
    let named = ConnectorInboundCallback {
        external_message_id: Some(PersonalText::new("M-1".to_owned())),
        ..one
    };
    holds(&world, 2, Reading::Read(vec![named.clone()]));
    holds(&world, 3, Reading::Read(vec![named]));
    assert_eq!(arrive(&world, 2).await, 200);
    assert_eq!(arrive(&world, 3).await, 409);
    let alarms = world.around.alarms.lock().unwrap().clone();
    assert!(alarms.contains(&("net-a".to_owned(), Alarm::MessageChanged)));
    assert_eq!(count(&world, "inbound"), "2");
}

// Verifies: CNX-042.
#[tokio::test]
async fn what_cannot_be_stored_is_answered_with_503() {
    let world = ready().await;
    holds(
        &world,
        1,
        Reading::Read(vec![callback("PaymentReceived", "1", "{}")]),
    );
    let broken = "CREATE FUNCTION connector.broken() RETURNS trigger LANGUAGE plpgsql AS \
                  $$ BEGIN RAISE EXCEPTION 'disk'; END $$; CREATE TRIGGER broken BEFORE INSERT \
                  ON connector.inbound FOR EACH ROW EXECUTE FUNCTION connector.broken()";
    let _ = world.db.ask(broken);
    assert_eq!(arrive(&world, 1).await, 503);
    assert_eq!(count(&world, "inbound"), "0");
}

// Verifies: CNX-044.
#[tokio::test]
async fn callbacks_of_a_subject_go_in_order_and_an_older_one_has_no_effect() {
    let world = ready().await;
    let at = |n: u8, millis: i64| {
        let one = ConnectorInboundCallback {
            external_ref: Some(PersonalText::new("EXT-9".to_owned())),
            occurred_at: Some(kit_ids::Instant::from_unix_millis(millis).unwrap()),
            ..callback("PaymentReceived", &n.to_string(), "{}")
        };
        holds(&world, n, Reading::Read(vec![one]));
    };
    at(1, START + 2);
    at(2, START + 3);
    at(3, START + 1);
    *world.around.book.failing.lock().unwrap() = true;
    assert_eq!(arrive(&world, 2).await, 200);
    assert_eq!(arrive(&world, 1).await, 200);
    hand(&world).await;
    *world.around.book.failing.lock().unwrap() = false;
    world.advance(2_000);
    hand(&world).await;
    hand(&world).await;
    let refs: Vec<String> = world
        .around
        .book
        .callbacks
        .lock()
        .unwrap()
        .iter()
        .map(|c| c.callback.callback_ref.as_str().to_owned())
        .collect();
    assert_eq!(refs, ["1", "2"], "the earlier one first");
    assert_eq!(arrive(&world, 3).await, 200);
    hand(&world).await;
    assert_eq!(handed(&world), 2);
    let late = "SELECT state || ' ' || effect FROM connector.inbound WHERE callback_ref = '3'";
    assert_eq!(world.db.ask(late), "handled false");
}

fn finished(world: &World, call: &str, connector: &str, forged: bool) -> ConnectorInboundCallback {
    let (instruction, permit) = {
        let sent = world.around.sim.received.lock().unwrap();
        let sent = &sent[0];
        (
            sent.instruction.clone().unwrap(),
            sent.permit.clone().unwrap(),
        )
    };
    let instruction = if forged { "another" } else { &instruction };
    let both = (instruction, permit.as_str());
    let statement = outcome(connector, both, SeenResult::Executed, "EXT-7");
    ConnectorInboundCallback {
        request_key: Some(UuidText::parse(call).unwrap()),
        statement: Some(Base64::parse(&crate::calls::base64(&statement)).unwrap()),
        ..callback("PaymentFinished", "1", "{}")
    }
}

// Verifies: CNX-023, CNX-110.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_statement_about_exactly_this_payment_finishes_it() {
    let world = ready().await;
    world.open("sms-a").await;
    world.around.sim.set(Mode::Lost);
    let id = pay(&world, 1).await;
    round(&world).await;
    let forged = finished(&world, &key(1), "net-a", true);
    holds(&world, 1, Reading::Read(vec![forged]));
    assert_eq!(arrive(&world, 1).await, 200);
    hand(&world).await;
    assert!(state(&world, &id).starts_with("unknown"));
    // The same key reported over another connector finds no call there.
    let other = finished(&world, &key(1), "net-a", false);
    let other = (sealed(2), Reading::Read(vec![other]));
    world.around.other.messages.lock().unwrap().push(other);
    let request = message(&world, 2, "sms-a", SENDER);
    assert_eq!(receive(&world, request).await.status, 200);
    hand(&world).await;
    assert!(state(&world, &id).starts_with("unknown"));
    let genuine = finished(&world, &key(1), "net-a", false);
    holds(&world, 3, Reading::Read(vec![genuine]));
    assert_eq!(arrive(&world, 3).await, 200);
    hand(&world).await;
    assert!(state(&world, &id).starts_with("done"));
    let evidence = "SELECT result_evidence FROM connector.call";
    assert_eq!(world.db.ask(evidence), "callback");
}

// Verifies: CNX-045.
#[tokio::test]
async fn a_result_without_a_call_becomes_an_item_and_creates_nothing() {
    let world = ready().await;
    let stray = ConnectorInboundCallback {
        request_key: Some(UuidText::parse(&key(9)).unwrap()),
        ..callback("PaymentFinished", "1", "{}")
    };
    holds(&world, 1, Reading::Read(vec![stray]));
    assert_eq!(arrive(&world, 1).await, 200);
    hand(&world).await;
    assert_eq!(
        (handed(&world), count(&world, "open_item")),
        (0, "0".into())
    );
    world.advance(121_000);
    hand(&world).await;
    assert_eq!(count(&world, "call"), "0");
    let item = "SELECT kind || ' ' || state FROM connector.open_item";
    assert_eq!(world.db.ask(item), "reference_unknown open");
    // One person cannot match it, and no decision of another kind fits it.
    let id = world.db.ask("SELECT id FROM connector.open_item");
    let request = |decision| connectors::DecideOpenItemRequest {
        item_id: UuidText::parse(&id).unwrap(),
        decision,
        reason_code: Code::parse("same_reference").unwrap(),
        call_id: Some(UuidText::parse(&key(9)).unwrap()),
        evidence_ref: None,
        wait_until: None,
    };
    let one = || kit_contract::testing::admitted::<op::DecideOpenItem>(Caller::Staff).unwrap();
    let matched = request(connectors::ConnectorDecision::Match);
    let refused = change!(world, op::DecideOpenItem, decide_open_item, one(), matched);
    assert!(format!("{refused:?}").contains("APPROVAL"), "{refused:?}");
    let skipped = request(connectors::ConnectorDecision::Keep);
    let refused = change!(world, op::DecideOpenItem, decide_open_item, one(), skipped);
    assert!(
        format!("{refused:?}").contains("ILLEGAL_STATE"),
        "{refused:?}"
    );
    let two = Ask::new(
        <op::DecideOpenItem as kit_contract::Declared>::OPERATION,
        Caller::Staff,
    )
    .unwrap()
    .showing(&[Approval::FourEyes, Approval::Reason])
    .call()
    .unwrap();
    let two = kit_contract::Admitted::<op::DecideOpenItem>::check(&two).unwrap();
    let gone = request(connectors::ConnectorDecision::Dismiss);
    change!(world, op::DecideOpenItem, decide_open_item, two, gone).unwrap();
    let after = "SELECT state || ' ' || (sealed IS NULL) FROM connector.inbound";
    assert_eq!(world.db.ask(after), "dismissed true");
    let again = world.by_hand("UPDATE connector.inbound SET state = 'handled', handled_at = now()");
    assert!(again.is_err(), "a dismissed callback is final");
}

fn asks(millis: i64) -> ConnectorInboundCallback {
    ConnectorInboundCallback {
        answer_by: Some(kit_ids::Instant::from_unix_millis(START + millis).unwrap()),
        ..callback("AuthorisationRequested", "1", "{\"amount\":\"100\"}")
    }
}

async fn over_gate(world: &World, n: u8, callback: ConnectorInboundCallback) -> DeliverResponse {
    let caller = admitted::<op::Deliver>(Module::Connectors);
    let mut ctx = world.context();
    let request = DeliverRequest {
        connector_id: Code::parse("net-a").unwrap(),
        raw_hash: Hash::parse(&hash_of(n)).unwrap(),
        masked_body_parts: Vec::new(),
        callbacks: vec![callback],
    };
    let done = world.module.deliver(&mut ctx, &caller, request);
    done.await.unwrap()
}

fn decides(world: &World, content: &str, thinking: u64) {
    *world.around.book.thinking.lock().unwrap() = thinking;
    *world.around.book.decision.lock().unwrap() = Some(ConnectorInboundAnswer {
        callback_ref: Code::parse("1").unwrap(),
        content_parts: vec![PersonalText::new(content.to_owned())],
        instruction: None,
        permit: None,
    });
}

fn said(response: &DeliverResponse) -> String {
    let parts = response.answers[0].content_parts.iter();
    parts.map(|p| p.reveal_for(&Shown).as_str()).collect()
}

// Verifies: CNX-046, CNX-047.
// Example: CNX-047/a.
#[tokio::test(flavor = "multi_thread")]
async fn money_leaves_no_answer_without_a_permit_and_no_answer_is_late() {
    let world = ready().await;
    let decline = "{\"decision\":\"decline\"}";
    decides(&world, "{\"decision\":\"approve\"}", 0);
    let got = over_gate(&world, 1, asks(2_000)).await;
    assert_eq!(said(&got), decline, "approve without a permit");
    decides(
        &world,
        "{\"decision\":\"approve_part\",\"x\":\"decline\"}",
        0,
    );
    assert_eq!(said(&over_gate(&world, 2, asks(2_000)).await), decline);
    // Too late: 200 ms before `answer_by` the safe answer goes.
    decides(&world, "{\"decision\":\"decline\",\"note\":\"own\"}", 600);
    assert_eq!(said(&over_gate(&world, 3, asks(500)).await), decline);
    // In time, and a refusal needs no permit.
    decides(&world, "{\"decision\":\"decline\",\"note\":\"own\"}", 0);
    let got = over_gate(&world, 4, asks(2_000)).await;
    assert!(said(&got).contains("own"));
    // A held connector asks nobody.
    let before = handed(&world);
    world
        .by_hand(
            "UPDATE connector.health SET state = 'paused', reason = 'staff', hold_callbacks = true",
        )
        .unwrap();
    assert_eq!(said(&over_gate(&world, 5, asks(2_000)).await), decline);
    assert_eq!(handed(&world), before);
}

// Verifies: CNX-043, CNX-046.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_of_a_waiting_message_gets_the_first_answer() {
    let world = ready().await;
    let waiting = ConnectorInboundCallback {
        answer_by: asks(2_000).answer_by,
        ..callback("PaymentReceived", "1", "{}")
    };
    holds(&world, 1, Reading::Read(vec![waiting]));
    decides(
        &world,
        "{\"decision\":\"accepted\",\"name\":\"SECRET-PERSON\"}",
        0,
    );
    let request = message(&world, 1, "net-a", SENDER);
    let first = receive(&world, request.clone()).await;
    let second = receive(&world, request).await;
    assert_eq!(first.status, 200);
    assert_eq!(first.body_parts, second.body_parts);
    assert_eq!(world.around.sim.written.lock().unwrap().len(), 1);
    assert_eq!(handed(&world), 1);
}
