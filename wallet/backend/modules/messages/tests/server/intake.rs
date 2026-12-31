// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! From events and requests to stored messages.

use std::sync::atomic::Ordering;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Declared, PersonalText, Refusal};
use kit_ids::{Instant, PartyId};
use messages::{
    Happening, MessageApi, MessageChannel::Email, MessageChannel::Push, MessageChannel::Sms,
    MessageError, MessageTopic, MessageValue, SendAgainRequest, SendAgainResponse, SendRequest,
    Standing, op,
};

use crate::world::{World, rule};

pub(crate) fn text(name: &str, value: &str) -> MessageValue {
    MessageValue {
        name: Code::parse(name).unwrap(),
        money: None,
        date: None,
        masked_account: None,
        party_id: None,
        text: Some(PersonalText::new(value.to_owned())),
    }
}

pub(crate) fn happening(id: &str, party: PartyId, note: &str) -> Happening {
    Happening {
        id: id.into(),
        event: "movement.completed".into(),
        subject: "wal_1".into(),
        card: None,
        at: Instant::from_unix_millis(1_800_000_000_000).unwrap(),
        persons: vec![("owner".into(), party)],
        values: vec![text("note", note), text("reference", "1234567890")],
    }
}

// Verifies: MSG-001, MSG-002, MSG-004.
// Example: MSG-002/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_event_twice_makes_one_message_for_each_person() {
    let world = World::new().await;
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Push]),
    );
    let (first, second) = (world.person().await, world.person().await);
    let mut event = happening("evt_1", first, "paid");
    event.persons.push(("owner".into(), second));
    event.persons.push(("other".into(), world.person().await));
    let (mut a, mut b) = (world.context(), world.context());
    let (one, two) = tokio::join!(
        world.module.take_event(&mut a, &event),
        world.module.take_event(&mut b, &event)
    );
    assert_eq!(one.unwrap(), two.unwrap());
    assert_eq!(world.count("message WHERE state = 'queued'"), "2");
    // Push now, SMS after the wait.
    assert_eq!(
        world.count("delivery WHERE channel = 'push' AND NOT fallback"),
        "2"
    );
    let later = "delivery WHERE channel = 'sms' AND fallback AND due_at > now()";
    assert_eq!(world.count(later), "2");
    let unknown = happening("evt_2", first, "x");
    let none = Happening {
        event: "nobody.knows".into(),
        ..unknown
    };
    assert_eq!(world.module.take_event(&mut a, &none).await.unwrap(), []);
}

// Verifies: MSG-005.
#[tokio::test]
async fn a_hostile_or_missing_value_makes_no_text_and_is_reported() {
    let world = World::new().await;
    let mut context = world.context();
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Sms]),
    );
    let party = world.person().await;
    let hostile = [
        "<b>x</b>",
        "see https://a.test",
        "go to evil.example",
        "a\u{202e}b",
        "a\u{0007}b",
        "a\nb",
        "PIN 1234 5678",
        "acct 001122334455",
        "",
    ];
    for (number, value) in hostile.iter().enumerate() {
        let event = happening(&format!("evt_{number}"), party, value);
        let refused = world
            .module
            .take_event(&mut context, &event)
            .await
            .unwrap_err();
        let shown = format!("{refused:?}");
        assert!(shown.contains("2251"), "{value:?}: {shown}");
        assert!(value.is_empty() || !shown.contains(value), "{shown}");
    }
    let mut missing = happening("evt_m", party, "ok");
    missing.values.pop();
    assert!(
        world
            .module
            .take_event(&mut context, &missing)
            .await
            .is_err()
    );
    let mut wrong = happening("evt_w", party, "ok");
    wrong.values[0].text = None;
    wrong.values[0].date = Some(kit_ids::CalendarDate::parse("2026-01-01").unwrap());
    assert!(world.module.take_event(&mut context, &wrong).await.is_err());
    assert_eq!(world.count("message"), "0");
    assert_eq!(
        world.count("withheld WHERE reason = 'placeholder_invalid'"),
        "11"
    );
    // Staff see each one.
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM message.kit_jobs WHERE state = 'failed'"),
        "11"
    );
}

// Verifies: MSG-005.
#[tokio::test]
async fn a_missing_text_is_reported_and_another_language_falls_back() {
    let world = World::new().await;
    let mut context = world.context();
    let mut bare = rule("no_text", MessageTopic::Money, &[Sms]);
    bare.to = "owner".into();
    world
        .book
        .rules
        .lock()
        .unwrap()
        .push(("movement.completed".into(), bare));
    let party = world.person().await;
    let event = happening("evt_1", party, "ok");
    let refused = world
        .module
        .take_event(&mut context, &event)
        .await
        .unwrap_err();
    assert!(format!("{refused:?}").contains("2250"));
    assert_eq!(world.count("message"), "0");
    world.book.rules.lock().unwrap().clear();
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Sms]),
    );
    world.change(party, |reach| {
        reach.language = kit_contract::Language::parse("fr").unwrap();
    });
    world
        .module
        .take_event(&mut context, &happening("evt_2", party, "ok"))
        .await
        .unwrap();
    assert_eq!(world.count("message WHERE language = 'en'"), "1");
}

// Verifies: MSG-006, MSG-012.
#[tokio::test]
async fn closed_and_dead_parties_and_parties_without_push() {
    let world = World::new().await;
    let mut context = world.context();
    let mut closure = rule("closed", MessageTopic::Money, &[Push]);
    closure.closure = true;
    world.book.add("closure", closure);
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Push]),
    );
    let party = world.person().await;
    world.change(party, |reach| reach.standing = Standing::Closed);
    let sent = world
        .module
        .take_event(&mut context, &happening("evt_1", party, "x"))
        .await;
    assert_eq!(sent.unwrap(), []);
    let mut about = happening("evt_2", party, "x");
    about.event = "closure".into();
    assert_eq!(
        world
            .module
            .take_event(&mut context, &about)
            .await
            .unwrap()
            .len(),
        1
    );
    for (number, standing) in [Standing::Deceased, Standing::Erased]
        .into_iter()
        .enumerate()
    {
        world.change(party, |reach| reach.standing = standing);
        about.id = format!("evt_{}", number + 3);
        assert_eq!(
            world.module.take_event(&mut context, &about).await.unwrap(),
            []
        );
    }
    assert_eq!(world.count("withheld WHERE reason LIKE 'party_%'"), "3");
    let other = world.person().await;
    world.by_hand("DELETE FROM message.push_address").unwrap();
    world
        .module
        .take_event(&mut context, &happening("evt_9", other, "x"))
        .await
        .unwrap();
    let now = "delivery d JOIN message.message m ON m.id = d.message_id \
               WHERE m.template_key = 'money_sent' AND d.channel = 'sms' AND d.due_at <= now()";
    assert_eq!(world.count(now), "1");
}

fn send(party: PartyId, note: &str) -> SendRequest {
    SendRequest {
        template_key: Code::parse("notice").unwrap(),
        party_id: Some(party),
        number: None,
        code: None,
        subject_ref: None,
        language: None,
        values: vec![text("note", note), text("reference", "r1")],
        document_refs: vec![],
    }
}

// Verifies: MSG-002, MSG-007.
#[tokio::test]
async fn a_repeated_request_and_a_message_sent_again() {
    let world = World::new().await;
    let mut context = world.context();
    world
        .book
        .add("none", rule("notice", MessageTopic::Service, &[Sms, Email]));
    let party = world.person().await;
    let ask = Ask::new(op::Send::OPERATION, Caller::System).unwrap();
    let call = ask
        .from_module(kit_contract::Module::Identity)
        .call()
        .unwrap();
    let identity = Admitted::<op::Send>::check(&call).unwrap();
    let module = &world.module;
    let first = module
        .send(&mut context, &identity, send(party, "a"))
        .await
        .unwrap();
    let again = module
        .send(&mut context, &identity, send(party, "a"))
        .await
        .unwrap();
    assert_eq!(first, again);
    world.change(party, |reach| reach.standing = Standing::Deceased);
    let later = module
        .send(&mut context, &identity, send(party, "a"))
        .await
        .unwrap();
    assert_eq!(first, later);
    world.change(party, |reach| reach.standing = Standing::Active);
    let other = module
        .send(&mut context, &identity, send(party, "b"))
        .await
        .unwrap_err();
    assert!(format!("{other:?}").contains("0007"), "{other:?}");
    assert_eq!(world.count("message"), "1");

    let id = first.message_id.unwrap();
    let request = SendAgainRequest {
        message_id: id,
        reason_code: Code::parse("asked").unwrap(),
    };
    let ask = || Ask::new(op::SendAgain::OPERATION, Caller::Staff).unwrap();
    // The same key twice.
    let first = sent_again(&world, ask(), &request, 1).await.unwrap();
    let repeat = sent_again(&world, ask(), &request, 1).await.unwrap();
    assert_eq!(first, repeat);
    assert_eq!(world.count("delivery WHERE resend"), "1");
    for (number, standing, taken) in [
        (2, Standing::Active, true),
        (3, Standing::Active, false),
        (4, Standing::Closed, false),
    ] {
        world.change(party, |reach| reach.standing = standing);
        let done = sent_again(&world, ask(), &request, number).await;
        assert_eq!(done.is_ok(), taken, "{done:?}");
        let told = format!("{done:?}");
        assert!(taken || told.contains("WLT-2264"), "{told}");
    }
    assert_eq!(world.count("delivery WHERE resend"), "2");
}

fn keyed(ask: &Ask, key: u8) -> kit_contract::Call {
    let key = format!("01900000-0000-7000-8000-0000000000{key:02}");
    let key = kit_contract::UuidText::parse(&key).unwrap();
    ask.call().unwrap().with_key(key)
}

async fn sent_again(
    world: &World,
    ask: Ask,
    request: &SendAgainRequest,
    key: u8,
) -> Result<SendAgainResponse, Refusal<MessageError>> {
    let admitted = Admitted::<op::SendAgain>::check(&keyed(&ask, key)).unwrap();
    let (module, mut context) = (&world.module, world.context());
    let admitted = &admitted;
    context
        .transaction_boxed(kit_db::Cause::operation("message.SendAgain"), |tx| {
            let request = request.clone();
            Box::pin(async move {
                Ok::<_, kit_db::DbError>(module.send_again(tx, admitted, request).await)
            })
        })
        .await
        .unwrap()
}

// Verifies: MSG-002.
#[tokio::test]
async fn the_database_refuses_changes_that_are_not_drawn() {
    let world = World::new().await;
    let mut context = world.context();
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Sms]),
    );
    let party = world.person().await;
    world
        .module
        .take_event(&mut context, &happening("evt_1", party, "x"))
        .await
        .unwrap();
    for statement in [
        "UPDATE message.message SET state = 'created'",
        "UPDATE message.message SET state = 'read'",
        "UPDATE message.message SET party_id = gen_random_uuid()",
        "UPDATE message.delivery SET state = 'handed_over'",
        "DELETE FROM message.message",
        "INSERT INTO message.message SELECT gen_random_uuid(), 'o', content, party_id, \
         template_key, subject, topic, category, closure, language, release, sealed, \
         happened, 'sent' FROM message.message",
    ] {
        assert!(world.by_hand(statement).is_err(), "{statement}");
    }
}

/// What the caller is told when a message to this person is asked for.
async fn told(world: &World, key: &str, party: PartyId) -> String {
    let ask = Ask::new(op::Send::OPERATION, Caller::System).unwrap();
    let ask = ask.from_module(kit_contract::Module::Identity);
    let number = u8::try_from(key.len()).unwrap();
    let admitted = Admitted::<op::Send>::check(&keyed(&ask, number)).unwrap();
    let request = SendRequest {
        template_key: Code::parse(key).unwrap(),
        ..send(party, "a")
    };
    let mut context = world.context();
    let done = world.module.send(&mut context, &admitted, request).await;
    format!("{:?}", done.unwrap_err())
}

// Verifies: MSG-002, MSG-049.
#[tokio::test]
async fn the_caller_is_told_why_nobody_gets_a_message() {
    let world = World::new().await;
    let offer = rule("offer", MessageTopic::Offers, &[Sms]);
    world.book.add("none", offer);
    world
        .book
        .add("none", rule("notice", MessageTopic::Service, &[Sms]));
    let party = world.person().await;
    let refused = told(&world, "offer", party).await;
    assert!(refused.contains("WLT-2255"), "{refused}");

    world.change(party, |reach| reach.marketing = true);
    let xaf = kit_money::Currency::parse("XAF").unwrap();
    let budget = kit_money::Money::new(xaf, 0);
    *world.book.budget.lock().unwrap() = Some(budget);
    let refused = told(&world, "offer", party).await;
    assert!(refused.contains("WLT-2260"), "{refused}");

    world.change(party, |reach| reach.standing = Standing::Deceased);
    let refused = told(&world, "notice", party).await;
    assert!(refused.contains("WLT-2252"), "{refused}");
    assert_eq!(world.count("message"), "0");
}

// Verifies: MSG-001, MSG-002, ARC-097.
#[tokio::test]
async fn while_parties_is_silent_nothing_is_given_up() {
    let world = World::new().await;
    let mut context = world.context();
    world.book.add(
        "movement.completed",
        rule("money_sent", MessageTopic::Money, &[Sms]),
    );
    let party = world.person().await;
    let event = happening("evt_1", party, "paid");
    let silent = |yes| world.people.1.store(yes, Ordering::SeqCst);
    silent(true);
    let refused = world.module.take_event(&mut context, &event).await;
    let shown = format!("{:?}", refused.unwrap_err());
    assert!(shown.contains("WLT-0010"), "{shown}");
    assert_eq!(world.count("message"), "0");
    assert_eq!(world.count("withheld"), "0");
    // The event comes again, and later once more.
    silent(false);
    for _ in 0..2 {
        let made = world.module.take_event(&mut context, &event).await;
        assert_eq!(made.unwrap().len(), 1);
    }
    assert_eq!(world.count("message"), "1");
}
