// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Card data, request and delivery.

use cards::CASES;
use serde_json::{Value, json};

use crate::world::{DAY, FINE_WALLET, OTHER, Who, World, amount, card, order};

/// Card numbers with a valid check digit, in the ways in which one is written.
const NUMBERS: [&str; 6] = [
    "4111111111111111",
    "4111 1111 1111 1111",
    "4111-1111-1111-1111",
    "x378282246310005",
    "4222222222222",
    "6200000000000000000",
];

/// The places of all texts in a request.
fn texts(value: &Value, at: &str, found: &mut Vec<String>) {
    match value {
        Value::String(_) => found.push(at.to_owned()),
        Value::Object(fields) => {
            for (name, field) in fields {
                texts(field, &format!("{at}/{name}"), found);
            }
        }
        Value::Array(items) => {
            for (place, item) in items.iter().enumerate() {
                texts(item, &format!("{at}/{place}"), found);
            }
        }
        _ => {}
    }
}

/// Everything that the module has stored.
fn all_rows(world: &World) -> String {
    let tables = [
        "card",
        "control",
        "authorisation",
        "reversal",
        "request",
        "kit_outbox",
    ];
    tables
        .map(|t| {
            world.ask(&format!(
                "SELECT string_agg(r::text, ' ') FROM cards.{t} AS r"
            ))
        })
        .join(" ")
}

// Verifies: CRD-001.
// Verifies: CRD-002.
// Verifies: SCR-002.
// Example: CRD-001/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_number_in_any_field_of_any_operation_is_refused_and_kept_nowhere() {
    let world = World::seeded().await;
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut sent = 0;
    for case in &cases {
        let name = case["operation"].as_str().unwrap();
        if !seen.insert(name) {
            continue;
        }
        let who = match case["caller"].as_str() {
            Some("staff") => Who::Staff,
            _ if name.starts_with("Handle") => Who::Processor,
            _ if name == "GetMasked" => Who::Messages,
            _ if [
                "ListAuthorisations",
                "Block",
                "Unblock",
                "ReleaseActivation",
            ]
            .contains(&name) =>
            {
                Who::Staff
            }
            _ => Who::Me,
        };
        let mut places = Vec::new();
        texts(&case["request"], "", &mut places);
        for (turn, place) in places.iter().enumerate() {
            let mut request = case["request"].clone();
            let number = NUMBERS[(turn + sent) % NUMBERS.len()];
            *request.pointer_mut(place).unwrap() = json!(number);
            let answer = world.by(who, name, request).await;
            assert_eq!(
                answer,
                Err("WLT-0002".to_owned()),
                "{name} {place} {number}"
            );
            sent += 1;
        }
    }
    assert!(seen.len() > 30 && sent > 40, "{} {sent}", seen.len());
    let rows = all_rows(&world);
    for part in ["4111", "3782822", "422222", "620000000"] {
        assert!(!rows.contains(part), "{part}");
    }
}

// Verifies: CRD-003.
// Example: CRD-003/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_secure_session_is_only_for_the_holder_and_is_kept_nowhere() {
    let world = World::seeded().await;
    for name in ["StartDetailsView", "StartPinChange"] {
        let own = json!({ "cardId": card(1) });
        let without = world.by(Who::Session, name, own.clone()).await;
        assert_eq!(without.unwrap_err(), "WLT-0012");
        let other = world.by(Who::Other, name, own.clone()).await;
        assert_eq!(other.unwrap_err(), "WLT-0004");
        let frozen = world.me(name, json!({ "cardId": card(4) })).await;
        assert_eq!(frozen.unwrap_err(), "WLT-1900");
        let session = world.me(name, own.clone()).await.unwrap();
        assert_eq!(session["session"], "session-1");
        world.outside.get().session_ended = true;
        assert_eq!(world.me(name, own).await.unwrap_err(), "WLT-1909");
        world.outside.get().session_ended = false;
    }
    assert!(!all_rows(&world).contains("session-1"));
}

// Verifies: CRD-010.
// Example: CRD-010/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_largest_number_of_cards_holds_also_for_requests_at_once() {
    let world = World::seeded().await;
    world.outside.get().max_cards = Some(7);
    let refused = world.me("Request", order("VIRTUAL")).await;
    assert_eq!(refused.unwrap_err(), "WLT-1901");
    assert_eq!(world.outside.get().issued.len(), 0);

    world.outside.get().max_cards = Some(8);
    let all = tokio::join!(
        world.me("Request", order("VIRTUAL")),
        world.me("Request", order("VIRTUAL")),
        world.me("Request", order("VIRTUAL")),
    );
    let made = [all.0, all.1, all.2].into_iter().flatten().count();
    assert_eq!(made, 1);
    assert_eq!(world.outside.get().issued.len(), 1);
}

// Verifies: CRD-010.
// Verifies: CRD-011.
// Verifies: CRD-012.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_outside_the_offer_the_names_or_the_places_is_refused() {
    let world = World::seeded().await;
    let changed = |form: &str, field: &str, value: Value| {
        let mut request = order(form);
        request[field] = value;
        request
    };
    let refusals = [
        (
            changed("VIRTUAL", "productCode", json!("unknown")),
            "WLT-1902",
        ),
        (
            changed(
                "VIRTUAL",
                "fundingRef",
                json!("wal_01m8qedc00e008000000000002"),
            ),
            "WLT-1902",
        ),
        (changed("VIRTUAL", "nameForm", json!("free")), "WLT-1903"),
        (
            changed("VIRTUAL", "deliveryAddressRef", json!("home")),
            "WLT-1904",
        ),
        (order("PHYSICAL"), "WLT-1904"),
        (
            changed("PHYSICAL", "deliveryAddressRef", json!("elsewhere")),
            "WLT-1904",
        ),
        (
            changed("PHYSICAL", "deliveryBranchCode", json!("nowhere")),
            "WLT-1904",
        ),
        (changed("VIRTUAL", "forPartyId", json!(OTHER)), "WLT-0004"),
    ];
    for (request, code) in refusals {
        assert_eq!(
            world.me("Request", request.clone()).await.unwrap_err(),
            code,
            "{request}"
        );
    }
    assert_eq!(world.outside.get().issued.len(), 0);
    world.outside.get().max_cards = Some(50);
    let sent = changed("PHYSICAL", "deliveryBranchCode", json!("central"));
    let made = world.me("Request", sent).await.unwrap();
    assert_eq!(made["card"]["state"], "CARD_STATE_PRODUCING");
}

// Verifies: CRD-013.
// Verifies: ARC-101.
#[tokio::test(flavor = "multi_thread")]
async fn the_fee_is_shown_reserved_booked_or_given_back() {
    let world = World::seeded().await;
    world.outside.get().paid_product = true;
    world.outside.get().max_cards = Some(50);
    let unseen = world.me("Request", order("VIRTUAL")).await;
    assert_eq!(unseen.unwrap_err(), "WLT-1902");
    let mut request = order("VIRTUAL");
    request["fee"] = amount("XAF", 500);

    let made = world.me("Request", request.clone()).await.unwrap();
    let id = made["card"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        world.outside.get().fees,
        [format!("reserve {id}"), format!("book {id}")]
    );

    // Without a reservation nothing is ordered.
    world.outside.get().fees.clear();
    world.outside.get().silent_money = true;
    let waiting = world.me("Request", request.clone()).await.unwrap();
    assert_eq!(waiting["card"]["state"], "CARD_STATE_REQUESTED");
    assert_eq!(world.outside.get().issued.len(), 1);

    // Cancelled before the processor has accepted: the reservation ends.
    world.outside.get().silent_money = false;
    world.outside.get().down = true;
    let approved = world.me("Request", request).await.unwrap();
    assert_eq!(approved["card"]["state"], "CARD_STATE_APPROVED");
    let id = approved["card"]["id"].clone();
    world.me("Cancel", json!({ "cardId": id })).await.unwrap();
    let id = id.as_str().unwrap();
    let fees = world.outside.get().fees.clone();
    assert!(fees.contains(&format!("release {id}")), "{fees:?}");
    assert!(!fees.contains(&format!("book {id}")));
}

// Verifies: CRD-014.
// Verifies: CRD-015.
// Example: CRD-014/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeated_request_is_one_card_ordered_under_one_key() {
    let world = World::seeded().await;
    world.outside.get().max_cards = Some(50);
    world.outside.get().down = true;
    let key = world.key();
    let first = world
        .send(Who::Me, key, "Request", order("VIRTUAL"))
        .await
        .unwrap();
    assert_eq!(first["card"]["state"], "CARD_STATE_APPROVED");
    world.outside.get().down = false;
    let again = world
        .send(Who::Me, key, "Request", order("VIRTUAL"))
        .await
        .unwrap();
    assert_eq!(again, first);
    world.run_due().await;
    let id = first["card"]["id"].as_str().unwrap();
    let issued = world.outside.get().issued.clone();
    assert!(
        issued.len() == 2 && issued.iter().all(|k| k == id),
        "{issued:?}"
    );
    let state = world.ask(&format!("SELECT state FROM cards.card WHERE id = '{id}'"));
    assert_eq!(state, "active");
    assert_eq!(world.events("issued"), "1");
    assert_eq!(world.events("activated"), "1");
}

// Verifies: CRD-001.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_number_from_the_processor_is_not_stored() {
    let world = World::seeded().await;
    world.outside.get().max_cards = Some(50);
    world.outside.get().card_ref = Some("4111 1111 1111 1111".to_owned());
    let made = world.me("Request", order("VIRTUAL")).await.unwrap();
    assert_eq!(made["card"]["state"], "CARD_STATE_APPROVED");
    assert!(!all_rows(&world).contains("4111"));
    assert_eq!(world.outside.get().alerts, ["card.processorData"]);
}

fn report(card_ref: &str, position: u32, state: &str) -> Value {
    json!({
        "cardRef": card_ref, "position": position.to_string(),
        "state": format!("CARD_PROCESSOR_STATE_{state}"),
    })
}

// Verifies: CRD-016.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeated_or_older_report_of_delivery_changes_nothing() {
    let world = World::seeded().await;
    let six = format!(
        "SELECT state || ' ' || version FROM cards.card WHERE id = '{}'",
        card(6)
    );
    world
        .processor("HandleStateChange", report("ref-6", 5, "SENT"))
        .await
        .unwrap();
    let after = world.ask(&six);
    assert!(after.starts_with("sent "), "{after}");
    for (position, state) in [(5, "SENT"), (4, "PRODUCING"), (3, "RETURNED")] {
        let old = report("ref-6", position, state);
        world.processor("HandleStateChange", old).await.unwrap();
        assert_eq!(world.ask(&six), after);
    }
    assert_eq!(world.events("deliveryChanged"), "1");
    let foreign = world.by(
        Who::Stranger,
        "HandleStateChange",
        report("ref-6", 9, "SENT"),
    );
    assert_eq!(foreign.await.unwrap_err(), "WLT-0004");
}

/// A single-use card and its reference at the processor.
async fn single_use(world: &World) -> (String, String) {
    world.outside.get().max_cards = Some(50);
    let made = world.me("Request", order("SINGLE_USE")).await.unwrap();
    let id = made["card"]["id"].as_str().unwrap().to_owned();
    let card_ref = world.ask(&format!(
        "SELECT processor_ref FROM cards.card WHERE id = '{id}'"
    ));
    (id, card_ref)
}

// Verifies: CRD-017.
#[tokio::test(flavor = "multi_thread")]
async fn a_single_use_card_pays_once_and_then_ends() {
    let world = World::seeded().await;
    let (id, card_ref) = single_use(&world).await;
    let (one, two) = tokio::join!(
        world.decided(&card_ref, "once-1", 100),
        world.decided(&card_ref, "once-2", 100),
    );
    let mut both = [one.clone(), two];
    both.sort();
    assert_eq!(both, ["approve", "card_state"]);
    assert_eq!(world.outside.get().holds.len(), 1);
    let approved = if one == "approve" { "once-1" } else { "once-2" };
    let back = json!({
        "reversalRef": "rev-once", "authorisationRef": approved,
        "amount": amount("XAF", 100), "reason": "CARD_REVERSAL_REASON_MERCHANT",
    });
    world.processor("HandleReversal", back).await.unwrap();
    let state = world.ask(&format!("SELECT state FROM cards.card WHERE id = '{id}'"));
    assert_eq!(state, "cancelled");

    let (unused, _) = single_use(&world).await;
    world.after(DAY);
    world.run_due().await;
    let state = world.ask(&format!(
        "SELECT state FROM cards.card WHERE id = '{unused}'"
    ));
    assert_eq!(state, "expired");
}

/// Card 2 as the card of a child, of which the person of the tests is the guardian.
fn child(world: &World) {
    world.outside.get().child = true;
    world.by_the_owner(&format!(
        "UPDATE cards.card SET controller = '{}' WHERE id = '{}';",
        crate::world::PERSON,
        card(2)
    ));
}

// Verifies: CRD-018.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_guardian_asks_for_and_widens_the_card_of_a_child() {
    let world = World::seeded().await;
    child(&world);
    world.outside.get().max_cards = Some(50);
    let mut own = order("VIRTUAL");
    own["fundingRef"] = json!("wal_01m8qedc00e008000000000002");
    let asked = world.by(Who::Other, "Request", own.clone()).await;
    assert_eq!(asked.unwrap_err(), "WLT-1920");
    own["forPartyId"] = json!(OTHER);
    let made = world.me("Request", own).await.unwrap();
    assert_eq!(made["card"]["controllerPartyId"], crate::world::PERSON);

    let widen = json!({ "cardId": card(2), "abroad": true });
    let narrow = json!({ "cardId": card(2), "online": false });
    world.by(Who::Other, "SetControls", narrow).await.unwrap();
    let tried = world.by(Who::Other, "SetControls", widen.clone()).await;
    assert_eq!(tried.unwrap_err(), "WLT-1920");
    world.me("SetControls", widen).await.unwrap();

    let damaged = json!({ "cardId": card(2), "reason": "CARD_REPLACE_REASON_DAMAGED",
        "newCard": true });
    let tried = world.by(Who::Other, "Replace", damaged).await;
    assert_eq!(tried.unwrap_err(), "WLT-1920");

    // A guardian who is one no longer widens nothing.
    world.outside.get().child = false;
    let again = json!({ "cardId": card(2), "online": true });
    assert_eq!(
        world.me("SetControls", again).await.unwrap_err(),
        "WLT-1920"
    );
}

// Verifies: CRD-018.
// Verifies: CRD-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_reports_a_loss_at_once_and_gets_no_new_card_alone() {
    let world = World::seeded().await;
    child(&world);
    let lost = json!({ "cardId": card(2), "reason": "CARD_REPLACE_REASON_LOST",
        "newCard": true });
    let done = world.by(Who::Other, "Replace", lost).await.unwrap();
    assert_eq!(done["card"]["state"], "CARD_STATE_CANCELLED");
    assert!(done["newCard"].is_null());
    assert_eq!(world.outside.get().issued.len(), 0);
}

// Verifies: CRD-001.
#[tokio::test(flavor = "multi_thread")]
async fn a_currency_with_three_decimals_stays_in_its_minor_units() {
    let world = World::seeded().await;
    world.outside.get().max_cards = Some(50);
    let mut request = order("VIRTUAL");
    request["fundingRef"] = json!(FINE_WALLET);
    let made = world.me("Request", request).await.unwrap();
    let id = made["card"]["id"].clone();
    let wrong = json!({ "cardId": id, "limitDay": amount("XAF", 2_000) });
    assert_eq!(world.me("SetLimits", wrong).await.unwrap_err(), "WLT-0002");
    let limit = json!({ "cardId": id, "limitPayment": amount("KWD", 1_500),
        "limitDay": amount("KWD", 2_000), "limitMonth": amount("KWD", 500_000) });
    let set = world.me("SetLimits", limit).await.unwrap();
    assert_eq!(set["controls"]["limitPayment"], amount("KWD", 1_500));
}
