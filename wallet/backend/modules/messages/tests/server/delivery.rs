// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Hand-over, repeats, fallback, reports and expiry.

use core::time::Duration;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Declared, Refusal};
use kit_ids::{MessageId, PartyId};
use messages::{
    Answer, MessageApi, MessageChannel::Push, MessageChannel::Sms, MessageChannel::Voice,
    MessageDeliveryState, MessageError, MessageTopic, ReportDeliveryRequest, ReportShownRequest,
    Standing, op,
};

use crate::intake::happening;
use crate::world::{World, rule};

/// A world with one message of `money_sent` for a new person.
async fn one(channels: &[messages::MessageChannel]) -> (World, PartyId, MessageId) {
    let world = World::new().await;
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, channels),
    );
    let party = world.person().await;
    let id = more(&world, "evt_1", party).await;
    (world, party, id)
}

async fn more(world: &World, event: &str, party: PartyId) -> MessageId {
    let event = happening(event, party, "paid");
    let mut context = world.context();
    let made = world.module.take_event(&mut context, &event).await.unwrap();
    made[0]
}

fn state(world: &World) -> String {
    world
        .db
        .ask("SELECT string_agg(state, ',' ORDER BY happened, id) FROM message.message")
}

fn deliveries(world: &World) -> String {
    world.db.ask(
        "SELECT string_agg(channel || ':' || state || coalesce(':' || reason, ''), ' ' \
         ORDER BY channel, number) FROM message.delivery",
    )
}

// Verifies: MSG-003, MSG-010.
// Example: MSG-010/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_sms_follows_a_push_that_is_not_shown() {
    let (world, _, _) = one(&[Push]).await;
    tokio::join!(world.deliver(), world.deliver());
    let [push, sms, _] = &world.providers[..] else {
        unreachable!()
    };
    assert_eq!((push.sent(), sms.sent()), (1, 0));
    assert_eq!(state(&world), "sent");
    assert!(!push.taken.lock().unwrap()[0].1.contains("paid"));
    world.pass_time();
    tokio::join!(world.deliver(), world.deliver());
    assert_eq!((push.sent(), sms.sent()), (1, 1));
    assert_eq!(
        sms.taken.lock().unwrap()[0].1,
        "The Institution: Note paid. Ref 1234567890"
    );
    report(&world, "sms-1", "rsms-1-1", MessageDeliveryState::Delivered).await;
    assert_eq!(state(&world), "delivered");
}

fn viewer() -> Admitted<op::ReportShown> {
    let ask = Ask::new(op::ReportShown::OPERATION, Caller::Customer).unwrap();
    Admitted::check(&ask.call().unwrap()).unwrap()
}

async fn shown(world: &World, id: MessageId) -> Result<(), Refusal<MessageError>> {
    let admitted = viewer();
    let (module, admitted) = (&world.module, &admitted);
    let mut context = world.context();
    context
        .transaction_boxed(kit_db::Cause::operation("message.ReportShown"), |tx| {
            let request = ReportShownRequest { message_id: id };
            Box::pin(async move {
                Ok::<_, kit_db::DbError>(module.report_shown(tx, admitted, request).await)
            })
        })
        .await
        .unwrap()
        .map(drop)
}

// Verifies: MSG-010, MSG-017.
#[tokio::test]
async fn a_shown_push_needs_no_sms_and_only_the_owner_can_say_so() {
    let world = World::new().await;
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Push]),
    );
    let party = viewer().principal().party().unwrap();
    world.register(party).await;
    let foreign = more(&world, "evt_0", world.person().await).await;
    let id = more(&world, "evt_1", party).await;
    world.deliver().await;
    assert!(format!("{:?}", shown(&world, foreign).await).contains("0004"));
    // A provider of push cannot say that the phone showed it.
    report(
        &world,
        "push-1",
        "rpush-1-1",
        MessageDeliveryState::Delivered,
    )
    .await;
    assert_eq!(state(&world), "sent,sent");
    shown(&world, id).await.unwrap();
    shown(&world, id).await.unwrap();
    assert_eq!(world.count("message WHERE state = 'delivered'"), "1");
    world.pass_time();
    world.deliver().await;
    // Only the SMS of the other person.
    assert_eq!(world.providers[1].sent(), 1);
    let own = "delivery WHERE reason = 'push_shown' AND message_id IN \
                       (SELECT id FROM message.message WHERE origin = 'event:evt_1')";
    assert_eq!(world.count(own), "1");
}

async fn report(world: &World, provider: &str, reference: &str, state: MessageDeliveryState) {
    let ask = Ask::new(op::ReportDelivery::OPERATION, Caller::Connector).unwrap();
    let call = ask.from_connector(provider).call().unwrap();
    let admitted = Admitted::<op::ReportDelivery>::check(&call).unwrap();
    let (module, admitted) = (&world.module, &admitted);
    let request = ReportDeliveryRequest {
        provider: Code::parse(provider).unwrap(),
        provider_ref: Code::parse(reference).unwrap(),
        state,
        reason: None,
        reply: None,
        reported_at: kit_ids::Instant::from_unix_millis(1_800_000_000_000).unwrap(),
    };
    let mut context = world.context();
    context
        .transaction_boxed(kit_db::Cause::operation("message.ReportDelivery"), |tx| {
            let request = request.clone();
            Box::pin(async move {
                Ok::<_, kit_db::DbError>(module.report_delivery(tx, admitted, request).await)
            })
        })
        .await
        .unwrap()
        .unwrap();
}

// Verifies: MSG-015, MSG-016.
// Example: MSG-015/a.
#[tokio::test]
async fn a_silent_provider_is_asked_before_another_one_gets_the_text() {
    let (world, _, _) = one(&[Sms]).await;
    let [_, first, second] = &world.providers[..] else {
        unreachable!()
    };
    first.sends.lock().unwrap().push_back(None);
    for _ in 0..3 {
        first.states.lock().unwrap().push_back(Answer::Unclear);
    }
    for _ in 0..5 {
        world.deliver().await;
        world.pass_time();
    }
    assert_eq!((first.sent(), second.sent()), (1, 1));
    assert_eq!(deliveries(&world), "sms:failed:unclear sms:handed_over");
}

// Verifies: MSG-015, MSG-016, MSG-019 (F). Fault: F-38.
#[tokio::test]
async fn while_one_provider_is_silent_each_message_arrives_once_by_the_other() {
    let (world, party, _) = one(&[Sms]).await;
    for event in ["evt_2", "evt_3"] {
        more(&world, event, party).await;
    }
    let [_, silent, other] = &world.providers[..] else {
        unreachable!()
    };
    silent.sends.lock().unwrap().extend([const { None }; 20]);
    for _ in 0..60 {
        silent.states.lock().unwrap().push_back(Answer::Unclear);
    }
    for _ in 0..24 {
        world.deliver().await;
        world.pass_time();
    }
    let taken = |line: &crate::world::Line| {
        let all = line.taken.lock().unwrap();
        let keys: std::collections::BTreeSet<_> = all.iter().map(|t| t.0.clone()).collect();
        (all.len(), keys.len())
    };
    // No text went to the silent one twice, and the other took each message once.
    let (sent, different) = taken(silent);
    assert_eq!(sent, different);
    assert_eq!(taken(other), (3, 3));
    assert_eq!(world.count("delivery WHERE state = 'handed_over'"), "3");
}

// Verifies: MSG-015.
#[tokio::test]
async fn attempts_grow_apart_and_end_in_a_failed_message() {
    let (world, _, _) = one(&[Sms]).await;
    let [_, first, second] = &world.providers[..] else {
        unreachable!()
    };
    for line in [first, second] {
        let mut sends = line.sends.lock().unwrap();
        sends.extend([Some(Answer::NotReceived), Some(Answer::NotReceived)]);
    }
    for _ in 0..6 {
        world.deliver().await;
        world.pass_time();
    }
    assert_eq!((first.sent(), second.sent()), (2, 2));
    assert_eq!(state(&world), "failed");
    assert_eq!(world.count("delivery WHERE state = 'failed'"), "4");
}

// Verifies: MSG-003.
#[tokio::test]
async fn after_a_stop_the_provider_is_asked_and_nothing_is_sent_twice() {
    let (world, _, _) = one(&[Sms]).await;
    // Claimed and then the program stopped.
    world
        .by_hand("UPDATE message.delivery SET called = true, claim = 1")
        .unwrap();
    let held = messages::Answer::Accepted(Code::parse("ref-1").unwrap());
    world.providers[1].states.lock().unwrap().push_back(held);
    world.deliver().await;
    assert_eq!(world.providers[1].sent(), 0);
    assert_eq!(deliveries(&world), "sms:handed_over");
}

// Verifies: MSG-017.
// Example: MSG-017/a.
#[tokio::test]
async fn a_report_that_is_foreign_repeated_or_late_changes_nothing() {
    let (world, _, _) = one(&[Sms]).await;
    world.deliver().await;
    report(&world, "sms-1", "no-such", MessageDeliveryState::Failed).await;
    report(&world, "sms-2", "rsms-1-1", MessageDeliveryState::Failed).await;
    assert_eq!(state(&world), "sent");
    report(&world, "sms-1", "rsms-1-1", MessageDeliveryState::Delivered).await;
    world
        .by_hand("UPDATE message.message SET state = 'read'")
        .unwrap();
    report(&world, "sms-1", "rsms-1-1", MessageDeliveryState::Failed).await;
    report(&world, "sms-1", "rsms-1-1", MessageDeliveryState::Delivered).await;
    world.pass_time();
    world.deliver().await;
    assert_eq!(state(&world), "read");
    assert_eq!(deliveries(&world), "sms:delivered");
    assert_eq!(world.count("message"), "1");
}

// Verifies: MSG-018.
// Example: MSG-018/a.
#[tokio::test]
async fn an_old_message_stays_in_the_inbox_and_goes_out_no_more() {
    let world = World::new().await;
    *world.book.expiry.lock().unwrap() = Some(Duration::ZERO);
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Sms]),
    );
    more(&world, "evt_1", world.person().await).await;
    world.deliver().await;
    assert_eq!(world.providers[1].sent(), 0);
    assert_eq!(state(&world), "expired");
}

// Verifies: MSG-019.
#[tokio::test]
async fn one_subject_keeps_its_order_and_a_failed_one_does_not_block() {
    let (world, party, _) = one(&[Sms]).await;
    more(&world, "evt_2", party).await;
    let first = &world.providers[1];
    first.sends.lock().unwrap().push_back(Some(Answer::Unclear));
    world.deliver().await;
    assert_eq!(first.sent(), 1, "the second waits for the first");
    let last = "UPDATE message.delivery SET asked = 3, try = 3 WHERE called";
    world.by_hand(last).unwrap();
    world.providers[1]
        .states
        .lock()
        .unwrap()
        .push_back(Answer::Unclear);
    world.pass_time();
    world.deliver().await;
    assert_eq!(state(&world), "failed,sent");
}

// Verifies: MSG-006, MSG-011, MSG-014.
#[tokio::test]
async fn critical_goes_on_both_at_once_voice_needs_a_connector_and_the_dead_get_nothing() {
    let world = World::new().await;
    let mut critical = rule("new_sign_in", MessageTopic::Security, &[Push, Voice]);
    critical.critical = true;
    world.book.add("movement.completed", critical);
    let (first, second) = (world.person().await, world.person().await);
    more(&world, "evt_1", first).await;
    assert_eq!(
        world.count("delivery WHERE due_at <= now() AND NOT fallback"),
        "2"
    );
    assert_eq!(world.count("delivery WHERE channel = 'voice'"), "0");
    more(&world, "evt_2", second).await;
    world.change(second, |reach| reach.standing = Standing::Deceased);
    world.deliver().await;
    assert_eq!(world.providers[0].sent() + world.providers[1].sent(), 2);
    assert_eq!(world.count("delivery WHERE reason = 'party_deceased'"), "2");
}

// Verifies: MSG-004, MSG-013.
#[tokio::test]
async fn many_security_messages_are_all_handed_over() {
    let world = World::new().await;
    world.book.add(
        "movement.completed",
        rule("alert", MessageTopic::Security, &[Sms]),
    );
    let party = world.person().await;
    for number in 0..20 {
        more(&world, &format!("evt_{number}"), party).await;
    }
    world.deliver().await;
    assert_eq!(world.providers[1].sent(), 20);
}
