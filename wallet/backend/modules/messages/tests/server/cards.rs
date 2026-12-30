// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Messages about a card: the digits are asked for, and stand in the finished message only.

use core::fmt::Write as _;
use core::time::Duration;

use kit_contract::{Language, PersonalText};
use kit_ids::{CardId, PartyId};
use messages::{Happening, Kind, MessageChannel, MessageError, MessageTopic, MessageValue, Rule};

use crate::intake::{happening, text};
use crate::world::{World, rule};

const DIGITS: &str = "4821";
const SHOWN: &str = "•••• 4821";

fn card() -> CardId {
    CardId::parse("crd_01m8qedc00e008000000000001").unwrap()
}

fn card_rule() -> Rule {
    let mut rule = rule("card_state", MessageTopic::Security, &[MessageChannel::Sms]);
    rule.placeholders.push(("card".into(), Kind::MaskedAccount));
    rule
}

fn frozen(world: &World, template: &str) {
    world.book.add("card.frozen", card_rule());
    let sms = MessageChannel::Sms;
    world.book.text_of("card_state", sms, "en", template);
    let inbox = MessageChannel::Inbox;
    world.book.text_of("card_word", inbox, "en", "your card");
}

fn about(id: &str, party: PartyId) -> Happening {
    Happening {
        event: "card.frozen".into(),
        subject: card().to_string(),
        card: Some(card()),
        ..happening(id, party, "ok")
    }
}

fn texts(world: &World) -> Vec<String> {
    let taken = world.providers[1].taken.lock().unwrap();
    taken.iter().map(|(_, text)| text.clone()).collect()
}

/// Neither as text nor as the bytes of that text.
fn assert_not_stored(world: &World) {
    let mut bytes = String::new();
    for byte in SHOWN.bytes() {
        write!(bytes, "{byte:02x}").unwrap();
    }
    let dump = world.db.ask(
        "SELECT string_agg(query_to_xml(format('SELECT t::text FROM %I.%I t', schemaname, \
         tablename), false, false, '')::text, '') FROM pg_tables WHERE schemaname = 'message'",
    );
    assert!(dump.contains("card_state"), "nothing was read");
    assert!(!dump.contains(SHOWN) && !dump.contains(&bytes));
}

// Verifies: ARC-071, MSG-001, MSG-005.
#[tokio::test(flavor = "multi_thread")]
async fn the_digits_are_asked_once_and_stand_in_the_finished_message_only() {
    let world = World::new().await;
    let mut context = world.context();
    frozen(&world, "Frozen: {card}");
    let answer = Some(DIGITS.to_owned());
    world.deck.cards.lock().unwrap().insert(card(), answer);
    let (first, second) = (world.person().await, world.person().await);
    let mut event = about("evt_1", first);
    event.persons.push(("owner".into(), second));
    // What the sender of an event says of the card does not count.
    event.values.push(MessageValue {
        masked_account: Some(PersonalText::new("**** 9999".into())),
        text: None,
        ..text("card", "")
    });
    let made = world.module.take_event(&mut context, &event).await.unwrap();
    assert_eq!(made.len(), 2);
    assert_eq!(*world.deck.asked.lock().unwrap(), [card()]);
    world.deliver().await;
    let sent = texts(&world);
    assert_eq!(sent.len(), 2);
    for sent in &sent {
        assert_eq!(sent, &format!("The Institution: Frozen: {SHOWN}"));
    }
    assert_not_stored(&world);
    assert!(!format!("{event:?} {made:?}").contains(DIGITS));
}

// Verifies: MSG-005, MSG-013.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_answer_the_message_leaves_in_time_with_the_neutral_word() {
    let world = World::new().await;
    let mut context = world.context();
    frozen(&world, "Frozen: {card}");
    let party = world.person().await;
    let answers = [
        None,
        Some(None),
        Some(Some("48211".to_owned())),
        Some(Some("48a1".to_owned())),
        Some(Some(String::new())),
    ];
    for (number, answer) in answers.into_iter().enumerate() {
        {
            let mut cards = world.deck.cards.lock().unwrap();
            cards.clear();
            if let Some(answer) = answer {
                cards.insert(card(), answer);
            }
        }
        let event = about(&format!("evt_{number}"), party);
        let limit = Duration::from_millis(2_500);
        let taken = world.module.take_event(&mut context, &event);
        let made = tokio::time::timeout(limit, taken).await;
        assert_eq!(made.unwrap().unwrap().len(), 1, "{number}");
    }
    // An event that names no card.
    let mut none = about("evt_none", party);
    none.card = None;
    world.module.take_event(&mut context, &none).await.unwrap();
    world.deliver().await;
    let sent = texts(&world);
    assert_eq!(sent.len(), 6);
    for sent in sent {
        assert_eq!(sent, "The Institution: Frozen: your card");
    }
}

// Verifies: MSG-005.
#[tokio::test]
async fn a_parked_event_holds_no_digits_and_a_text_pack_needs_the_neutral_word() {
    let world = World::new().await;
    let mut context = world.context();
    frozen(&world, "Frozen: {card} {note}");
    let answer = Some(DIGITS.to_owned());
    world.deck.cards.lock().unwrap().insert(card(), answer);
    let party = world.person().await;
    let mut event = about("evt_1", party);
    event.values.clear();
    let refused = world.module.take_event(&mut context, &event).await;
    let refused = format!("{:?}", refused.unwrap_err());
    assert!(
        refused.contains("2251") && !refused.contains(DIGITS),
        "{refused}"
    );
    assert_eq!(world.count("withheld"), "1");
    assert_not_stored(&world);

    let en = [Language::parse("en").unwrap()];
    let release = "a".repeat(64);
    let faults = |world: &World| {
        let found = world.module.check_texts(&release, &en);
        found
            .into_iter()
            .filter_map(|f| f.fault)
            .collect::<Vec<_>>()
    };
    assert!(!faults(&world).contains(&MessageError::TemplateUnknown));
    let at = (
        "card_word".to_owned(),
        MessageChannel::Inbox.code(),
        "en".to_owned(),
    );
    for word in [
        "",
        "see www.example.test",
        "a word that is far too long for a card",
    ] {
        world
            .book
            .stored
            .lock()
            .unwrap()
            .insert(at.clone(), word.into());
        assert!(
            faults(&world).contains(&MessageError::TemplateUnknown),
            "{word}"
        );
    }
    world.book.stored.lock().unwrap().remove(&at);
    assert!(faults(&world).contains(&MessageError::TemplateUnknown));
}
