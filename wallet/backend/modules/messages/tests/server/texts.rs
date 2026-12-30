// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What may stand in a text, and the check, preview and test of templates.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Declared, Hash, Language, PersonalText, Refusal};
use kit_ids::PartyId;
use kit_money::{Currency, Money};
use messages::{
    MessageApi, MessageChannel::Email, MessageChannel::Push, MessageChannel::Sms, MessageError,
    MessageTopic, MessageValue, PreviewTemplateRequest, TestTemplateRequest, op,
};

use crate::intake::{happening, text};
use crate::world::{World, rule};

/// A party as the database writes it.
pub(crate) fn uuid(party: PartyId) -> String {
    format!("{:032x}", u128::from_be_bytes(party.to_bytes()))
}

fn amount() -> MessageValue {
    MessageValue {
        money: Some(Money::new(Currency::parse("XAF").unwrap(), 500)),
        text: None,
        ..text("money", "x")
    }
}

fn faults(world: &World) -> Vec<(String, String)> {
    let found = world.module.check_texts("release-1", &[]);
    found
        .into_iter()
        .filter_map(|f| f.fault.map(|fault| (f.template_key, format!("{fault:?}"))))
        .collect()
}

// Verifies: MSG-020, MSG-021.
// Example: MSG-020/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_locked_screen_shows_no_amount_and_an_sms_names_the_institution() {
    let world = World::new().await;
    world.book.add(
        "movement.completed",
        rule("money_received", MessageTopic::Money, &[Push]),
    );
    let book = &world.book;
    book.text_of("money_received", Push, "en", "You received money.");
    book.text_of(
        "money_received",
        Sms,
        "en",
        "{money} received. Ref {reference}",
    );
    let party = world.person().await;
    let mut event = happening("evt_1", party, "x");
    event.values.push(amount());
    let mut context = world.context();
    world.module.take_event(&mut context, &event).await.unwrap();
    world.deliver().await;
    world.pass_time();
    world.deliver().await;
    let [push, sms, _] = &world.providers[..] else {
        unreachable!()
    };
    assert_eq!(push.taken.lock().unwrap()[0].1, "You received money.");
    let sent = sms.taken.lock().unwrap()[0].1.clone();
    assert_eq!(sent, "The Institution: XAF 500 received. Ref 1234567890");
}

// Verifies: MSG-022, MSG-030, MSG-031, MSG-032.
// Example: MSG-022/a.
// Example: MSG-031/a.
#[tokio::test]
async fn the_check_of_a_pack_refuses_unsafe_broken_missing_and_long_texts() {
    let world = World::new().await;
    for (key, sms) in [
        ("link", "See www.example.org Ref {reference}"),
        ("asks", "Reply with your PIN to confirm."),
        ("warns", "Never share your PIN. Ref {reference}"),
        ("long", "{note}{note}{note}{note}{note} {reference}"),
        ("unnamed", "Hello {nobody}"),
    ] {
        world
            .book
            .add("e", rule(key, MessageTopic::Service, &[Sms]));
        world.book.text_of(key, Sms, "en", sms);
    }
    let ucs = format!("{}{{note}}", "ж".repeat(10));
    world
        .book
        .add("e", rule("ucs", MessageTopic::Service, &[Sms]));
    world.book.text_of("ucs", Sms, "en", &ucs);
    world
        .book
        .add("e", rule("push", MessageTopic::Service, &[Push]));
    world.book.text_of("push", Push, "en", "You got {money}");
    world
        .book
        .add("e", rule("mail", MessageTopic::Service, &[Email]));
    world.book.text_of("mail", Email, "en", "{note}");
    let mut absent = rule("absent", MessageTopic::Service, &[]);
    absent.steps = vec![];
    world.book.rules.lock().unwrap().push(("e".into(), absent));

    let found = faults(&world);
    let of = |key: &str| {
        let mut all = found.iter().filter(|(k, _)| k == key);
        all.next().map(|(_, fault)| fault.as_str())
    };
    assert_eq!(of("link"), Some("WLT-2263 UNSAFE_TEXT"));
    assert_eq!(of("asks"), Some("WLT-2263 UNSAFE_TEXT"));
    assert_eq!(of("warns"), None);
    assert_eq!(of("long"), Some("WLT-2251 PLACEHOLDER_INVALID"));
    assert_eq!(of("unnamed"), Some("WLT-2251 PLACEHOLDER_INVALID"));
    assert_eq!(of("push"), Some("WLT-2251 PLACEHOLDER_INVALID"));
    assert_eq!(of("mail"), Some("WLT-2251 PLACEHOLDER_INVALID"));
    assert_eq!(of("absent"), Some("WLT-2250 TEMPLATE_UNKNOWN"));
    // 10 + 100 characters and the name, in UCS-2: two parts, warned with the price.
    let all = world.module.check_texts("release-1", &[]);
    let ucs = all.iter().find(|f| f.template_key == "ucs").unwrap();
    assert_eq!((ucs.fault.is_none(), ucs.parts), (true, 2));
    assert_eq!(ucs.cost.unwrap().minor_units(), 40);
}

fn staff<O: Declared>() -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Staff).unwrap();
    Admitted::check(&ask.call().unwrap()).unwrap()
}

// Verifies: MSG-033, MSG-024.
#[tokio::test]
async fn staff_preview_a_text_and_test_it_only_on_a_staff_phone() {
    let world = World::new().await;
    world
        .book
        .add("e", rule("notice", MessageTopic::Service, &[Sms, Email]));
    let mut context = world.context();
    let release = Hash::parse(&"a".repeat(64)).unwrap();
    let preview = PreviewTemplateRequest {
        template_key: Code::parse("notice").unwrap(),
        channel: Email,
        language: Language::parse("en").unwrap(),
        release: release.clone(),
        values: vec![text("note", "secret detail"), text("reference", "r1")],
    };
    // The text of the email holds a value of the person: refused.
    let refused = world
        .module
        .preview_template(&mut context, &staff(), preview)
        .await;
    assert!(matches!(
        refused,
        Err(Refusal::Module(MessageError::PlaceholderInvalid))
    ));
    let test = |number: &str| TestTemplateRequest {
        template_key: Code::parse("notice").unwrap(),
        channel: Sms,
        language: Language::parse("en").unwrap(),
        release: release.clone(),
        values: vec![text("note", "n"), text("reference", "r1")],
        number: PersonalText::new(number.into()),
    };
    let admitted = staff::<op::TestTemplate>();
    let module = &world.module;
    let other = test("+99955500000");
    let other = module.test_template(&mut context, &admitted, other).await;
    assert!(format!("{other:?}").contains("WLT-2261"));
    assert_eq!(world.providers[1].sent(), 0);
    let own = test("+99900011100");
    module
        .test_template(&mut context, &admitted, own)
        .await
        .unwrap();
    assert_eq!(world.providers[1].sent(), 1);
}

// Verifies: MSG-025, MSG-024.
#[tokio::test(flavor = "multi_thread")]
async fn email_goes_out_only_from_a_domain_that_passed_its_check() {
    let world = World::new().await;
    world
        .book
        .add("e", rule("notice", MessageTopic::Service, &[Email]));
    world.book.text_of("notice", Email, "en", "News for you.");
    let mut context = world.context();
    let mut event = happening("evt_1", world.person().await, "x");
    event.event = "e".into();
    let party = event.persons[0].1;
    world.change(party, |reach| reach.email = true);
    let confirmed = format!(
        "INSERT INTO message.email_state (party_id, address_hash, confirmed_at, tries_left) \
         VALUES ('{}', '\\x00', now(), 0)",
        uuid(party)
    );
    world.by_hand(&confirmed).unwrap();
    for (passed, sent) in [(None, 0), (Some(false), 0), (Some(true), 1)] {
        *world.mail.domain.lock().unwrap() = passed;
        world.module.check_domains(&mut context).await.unwrap();
        event.id = format!("evt_{passed:?}");
        world.module.take_event(&mut context, &event).await.unwrap();
        world.deliver().await;
        assert_eq!(world.mail.sent(), sent, "{passed:?}");
    }
    let body = world.mail.taken.lock().unwrap()[0].1.clone();
    assert_eq!(body, "News for you.\nOpen the app to read it.");
}

// Verifies: MSG-022, MSG-030.
#[tokio::test]
async fn a_language_without_its_words_releases_no_template() {
    let world = World::new().await;
    world
        .book
        .add("e", rule("plain", MessageTopic::Service, &[Sms]));
    for language in ["en", "es"] {
        world
            .book
            .text_of("plain", messages::MessageChannel::Inbox, language, "Hola");
        world.book.text_of("plain", Sms, language, "Hola");
    }
    let spanish = Language::parse("es").unwrap();
    let found = world.module.check_texts("release-1", &[spanish]);
    let faulty: Vec<_> = found
        .iter()
        .filter(|f| f.fault.is_some())
        .map(|f| f.language.as_str())
        .collect();
    assert_eq!(faulty, ["es", "es"]);
}
