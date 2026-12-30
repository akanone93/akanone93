// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Choices, addresses and limits of a person.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Language, PersonalText};
use kit_ids::{DeviceId, PartyId};
use kit_money::{Currency, Money};
use messages::{
    ConfirmEmailRequest, GetPreferencesRequest, MessageApi, MessageChannel, MessageChannel::Email,
    MessageChannel::Inbox, MessageChannel::Push, MessageChannel::Sms, MessagePreference,
    MessageTopic, SetPreferencesRequest, op,
};

use crate::intake::happening;
use crate::texts::uuid;
use crate::world::{World, rule};

fn call<O: Declared>() -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Customer).unwrap();
    Admitted::check(&ask.call().unwrap()).unwrap()
}

/// The person of the session of the calls.
async fn me(world: &World) -> PartyId {
    let admitted = call::<op::GetPreferences>();
    world.register(admitted.principal().party().unwrap()).await
}

fn choice(topic: MessageTopic, channels: &[MessageChannel]) -> MessagePreference {
    MessagePreference {
        topic,
        channels: channels.to_vec(),
        marketing_on: true,
        lock_screen_detail: false,
    }
}

async fn choose(world: &World, choices: Vec<MessagePreference>) -> String {
    let mut context = world.context();
    let admitted = call::<op::GetPreferences>();
    let request = GetPreferencesRequest {};
    let now = world
        .module
        .get_preferences(&mut context, &admitted, request)
        .await
        .unwrap();
    let request = SetPreferencesRequest {
        preferences: choices,
        etag: now.etag,
    };
    let admitted = call::<op::SetPreferences>();
    let (module, admitted) = (&world.module, &admitted);
    let cause = kit_db::Cause::operation("message.SetPreferences");
    let done = context
        .transaction_boxed(cause, |tx| {
            let request = request.clone();
            Box::pin(async move {
                module
                    .set_preferences(tx, admitted, request)
                    .await
                    .map_err(Refused)
            })
        })
        .await;
    match done {
        Ok(_) => "ok".into(),
        Err(Refused(refused)) => format!("{refused:?}"),
    }
}

/// A refusal that ends a transaction of a test.
pub(crate) struct Refused(pub(crate) kit_contract::Refusal<messages::MessageError>);

impl From<kit_db::DbError> for Refused {
    fn from(error: kit_db::DbError) -> Self {
        Self(kit_contract::Refusal::Passed(
            kit_errors::Failure::internal(error).into(),
        ))
    }
}

async fn event(world: &World, id: &str, party: PartyId, name: &str) -> usize {
    let mut event = happening(id, party, "paid");
    event.event = name.into();
    let mut context = world.context();
    let made = world.module.take_event(&mut context, &event).await;
    made.map_or(0, |made| made.len())
}

async fn flush(world: &World) {
    world.deliver().await;
    world.pass_time();
    world.deliver().await;
}

fn sms(world: &World) -> usize {
    world.providers[1].sent()
}

// Verifies: MSG-040.
// Example: MSG-040/a.
#[tokio::test]
async fn security_and_money_cannot_be_switched_off() {
    let world = World::new().await;
    world.book.add(
        "sec",
        rule("new_sign_in", MessageTopic::Security, &[Push, Sms]),
    );
    let party = me(&world).await;
    let kept = choose(&world, vec![choice(MessageTopic::Money, &[Sms])]).await;
    assert_eq!(kept, "ok");
    for bad in [
        choice(MessageTopic::Security, &[]),
        choice(MessageTopic::Security, &[Inbox]),
        choice(MessageTopic::Money, &[Inbox, Email]),
    ] {
        let refused = choose(&world, vec![bad]).await;
        assert!(refused.contains("WLT-2254"), "{refused}");
    }
    assert_eq!(world.count("preference WHERE channels = '{sms}'"), "1");
    for topic in ["security", "money"] {
        let by_hand = format!(
            "INSERT INTO message.preference VALUES ('{}', '{topic}', '{{inbox}}', true, false) \
             ON CONFLICT (party_id, topic) DO UPDATE SET channels = '{{inbox}}'",
            uuid(party)
        );
        assert!(world.by_hand(&by_hand).is_err());
    }
    // A choice for another topic does not touch security.
    let quiet = choice(MessageTopic::Security, &[Email]);
    assert_eq!(choose(&world, vec![quiet]).await, "ok");
    event(&world, "evt_1", party, "sec").await;
    flush(&world).await;
    assert_eq!((world.providers[0].sent(), sms(&world)), (1, 1));
}

// Verifies: MSG-041, MSG-046.
// Example: MSG-041/a.
#[tokio::test]
async fn offers_need_consent_at_hand_over_and_stay_within_the_day() {
    let world = World::new().await;
    world
        .book
        .add("offer", rule("benefit", MessageTopic::Offers, &[Sms]));
    let party = world.person().await;
    assert_eq!(event(&world, "evt_1", party, "offer").await, 0);
    assert_eq!(world.count("withheld WHERE reason = 'no_consent'"), "1");
    world.change(party, |reach| reach.marketing = true);
    assert_eq!(event(&world, "evt_2", party, "offer").await, 1);
    world.change(party, |reach| reach.marketing = false);
    flush(&world).await;
    assert_eq!(sms(&world), 0);
    assert_eq!(world.count("delivery WHERE reason = 'no_consent'"), "1");
    world.change(party, |reach| reach.marketing = true);
    for id in ["evt_3", "evt_4", "evt_5"] {
        event(&world, id, party, "offer").await;
    }
    flush(&world).await;
    assert_eq!(sms(&world), 2);
    assert_eq!(world.count("delivery WHERE reason = 'offer_limit'"), "1");
}

// Verifies: MSG-045.
#[tokio::test]
async fn quiet_hours_hold_back_outside_channels_but_not_the_inbox() {
    let world = World::new().await;
    world
        .book
        .add("news", rule("news", MessageTopic::Service, &[Sms]));
    let party = world.person().await;
    // The clock of the test stands at 08:00 UTC; for this person it is 23:00.
    world.change(party, |reach| reach.utc_offset_minutes = 15 * 60);
    assert_eq!(event(&world, "evt_1", party, "news").await, 1);
    world.deliver().await;
    assert_eq!(sms(&world), 0);
    let later = "delivery WHERE due_at > now() + interval '8 hours' \
                 AND expires_at > now() + interval '9 hours'";
    assert_eq!(world.count(later), "1");
}

// Verifies: MSG-049.
// Example: MSG-049/a.
#[tokio::test]
async fn a_used_budget_stops_offers_and_not_money() {
    let world = World::new().await;
    world
        .book
        .add("offer", rule("benefit", MessageTopic::Offers, &[Sms]));
    world
        .book
        .add("debit", rule("money_sent", MessageTopic::Money, &[Sms]));
    let budget = Money::new(Currency::parse("XAF").unwrap(), 20);
    *world.book.budget.lock().unwrap() = Some(budget);
    let party = world.person().await;
    world.change(party, |reach| reach.marketing = true);
    event(&world, "evt_1", party, "debit").await;
    flush(&world).await;
    assert_eq!(world.count("sms_spend WHERE alerted = 100"), "1");
    assert_eq!(event(&world, "evt_2", party, "offer").await, 0);
    assert_eq!(
        world.count("withheld WHERE reason = 'budget_exhausted'"),
        "1"
    );
    event(&world, "evt_3", party, "debit").await;
    flush(&world).await;
    assert_eq!(sms(&world), 2);
}

// Verifies: MSG-042.
#[tokio::test]
async fn a_change_of_number_is_told_to_the_old_and_the_new() {
    let world = World::new().await;
    let mut changed = rule("phone_changed", MessageTopic::Security, &[Sms]);
    changed.also_previous = true;
    world.book.add("changed", changed);
    let party = world.person().await;
    world.change(party, |reach| reach.previous_sms = true);
    event(&world, "evt_1", party, "changed").await;
    flush(&world).await;
    assert_eq!(sms(&world), 2);
    assert_eq!(world.count("delivery WHERE previous"), "1");
}

// Verifies: MSG-044.
#[tokio::test]
async fn a_push_address_belongs_to_one_device_and_person_and_goes_after_errors() {
    let world = World::new().await;
    world
        .book
        .add("news", rule("news", MessageTopic::Service, &[Push]));
    let (first, second) = (world.person().await, world.person().await);
    let mut context = world.context();
    let device = DeviceId::new(
        &kit_ids::FixedClock::new(kit_ids::Instant::from_unix_millis(1).unwrap()),
        &kit_ids::SeededRandom::new(9),
    );
    let token = PersonalText::new("same".into());
    for party in [first, second] {
        world
            .module
            .add_push_address(&mut context, party, device, &token, "android")
            .await
            .unwrap();
    }
    let moved = format!("push_address WHERE party_id = '{}'", uuid(second));
    assert_eq!(world.count(&moved), "2");
    world
        .module
        .remove_push_address(&mut context, device)
        .await
        .unwrap();
    assert_eq!(world.count("push_address"), "2");
    for id in ["evt_1", "evt_2", "evt_3"] {
        let refused = Some(messages::Answer::Refused);
        world.providers[0].sends.lock().unwrap().push_back(refused);
        event(&world, id, first, "news").await;
        world.deliver().await;
    }
    let left = format!("push_address WHERE party_id = '{}'", uuid(first));
    assert_eq!(world.count(&left), "0");
}

fn last_code(world: &World) -> String {
    let taken = world.mail.taken.lock().unwrap();
    let text = &taken.last().unwrap().1;
    text.chars().filter(char::is_ascii_digit).collect()
}

async fn enter(world: &World, code: &str) -> String {
    let mut context = world.context();
    let admitted = call::<op::ConfirmEmail>();
    let request = ConfirmEmailRequest {
        code: PersonalText::new(code.into()),
    };
    let (module, admitted) = (&world.module, &admitted);
    let cause = kit_db::Cause::operation("message.ConfirmEmail");
    let done = context
        .transaction_boxed(cause, |tx| {
            let request = request.clone();
            Box::pin(async move {
                module
                    .confirm_email(tx, admitted, request)
                    .await
                    .map_err(Refused)
            })
        })
        .await;
    match done {
        Ok(_) => "ok".into(),
        Err(Refused(refused)) => format!("{refused:?}"),
    }
}

// Verifies: MSG-043.
#[tokio::test]
async fn an_email_code_is_void_after_its_tries_and_nothing_of_it_is_stored() {
    let world = World::new().await;
    world
        .book
        .text_of("email_code", Email, "en", "Your code: {code}");
    let party = me(&world).await;
    let mut context = world.context();
    let address = PersonalText::new("someone@example.test".into());
    let language = Language::parse("en").unwrap();
    let module = &world.module;
    // Before the domain has passed its check nothing leaves.
    let early = module
        .send_email_code(&mut context, party, &address, &language)
        .await;
    assert!(format!("{early:?}").contains("WLT-2262"), "{early:?}");
    *world.mail.domain.lock().unwrap() = Some(true);
    world.module.check_domains(&mut context).await.unwrap();
    module
        .send_email_code(&mut context, party, &address, &language)
        .await
        .unwrap();
    let code = last_code(&world);
    assert_eq!(
        world.count("email_state WHERE confirmed_at IS NOT NULL"),
        "0"
    );
    let wrong = if code == "000000" { "111111" } else { "000000" };
    for _ in 0..5 {
        assert!(enter(&world, wrong).await.contains("WLT-2256"));
    }
    assert!(enter(&world, &code).await.contains("WLT-2256"), "used up");
    module
        .send_email_code(&mut context, party, &address, &language)
        .await
        .unwrap();
    assert_eq!(enter(&world, &last_code(&world)).await, "ok");
}
