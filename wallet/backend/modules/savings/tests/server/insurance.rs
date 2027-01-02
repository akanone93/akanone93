// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Insurance under attack: premiums, quotes, an insurer that does not answer, renewal,
//! cancellation and the money of claims.

use savings::{ClaimReport, CoverState, InsurerPayment, InsurerReference};
use serde_json::{Value, json};

use crate::outside::{wallet, xaf};
use crate::world::World;

async fn quote(world: &World, key: u32) -> String {
    let request = json!({"insurerCode": "sample", "productCode": "sample"});
    let answer = world.me("QuotePolicy", key, request).await.unwrap();
    answer["quote"]["quoteRef"].as_str().unwrap().to_owned()
}

fn sale(quote_ref: &str) -> Value {
    json!({"quoteRef": quote_ref, "disclosureVersion": 1, "autoRenew": false,
        "sourceWalletId": wallet("01").to_string()})
}

async fn run(world: &World) {
    let mut context = world.context();
    world.module.run_insurance(&mut context).await.unwrap();
}

fn state_of(world: &World) -> String {
    world
        .db
        .ask("SELECT string_agg(state, ',') FROM savings.policy")
}

/// The premiums that were booked, and what has left the wallet.
fn booked(world: &World) -> (usize, i64) {
    let outside = world.module.outside().state();
    let count = outside
        .moved
        .keys()
        .filter(|k| k.starts_with("premium:"))
        .count();
    (count, 100_000 - outside.balance(wallet("01")))
}

/// A bought policy of the signed-in person; its ID.
async fn bought(world: &World) -> String {
    let quote_ref = quote(world, 1).await;
    let request = sale(&quote_ref);
    let answer = world.approved("BuyPolicy", 2, request).await.unwrap();
    assert_eq!(answer["policy"]["state"], "SAVINGS_POLICY_STATE_ACTIVE");
    answer["policy"]["id"].as_str().unwrap().to_owned()
}

fn told(world: &World, kind: &str) -> String {
    world.db.ask(&format!(
        "SELECT count(*) FROM savings.kit_outbox WHERE kind LIKE '%{kind}%'"
    ))
}

// Verifies: SAV-061.
// Example: SAV-061/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_quote_is_used_once_in_time_and_by_its_person() {
    let world = World::new().await;
    let quote_ref = quote(&world, 1).await;
    let stranger = world.stranger("BuyPolicy", 2, sale(&quote_ref)).await;
    assert!(stranger.is_err());
    let late = world.module.outside().state().insurer.offer.clone();
    world.module.outside().state().insurer.offer.expires_at =
        kit_ids::Instant::parse("2026-12-01T09:00:00.000Z").unwrap();
    let ended = quote(&world, 3).await;
    let refused = world.approved("BuyPolicy", 4, sale(&ended)).await;
    assert_eq!(refused.unwrap_err(), "WLT-2020");
    assert_eq!(booked(&world), (0, 0));
    assert!(world.module.outside().state().reserved.is_empty());
    world.module.outside().state().insurer.offer = late;
    let first = world
        .approved("BuyPolicy", 5, sale(&quote_ref))
        .await
        .unwrap();
    let again = world
        .approved("BuyPolicy", 5, sale(&quote_ref))
        .await
        .unwrap();
    assert_eq!(first, again);
    let twice = world.approved("BuyPolicy", 6, sale(&quote_ref)).await;
    assert_eq!(twice.unwrap_err(), "WLT-2020");
    assert_eq!(booked(&world), (1, 5000));
    assert_eq!(world.module.outside().state().insurer.purchases, 1);
}

// Verifies: SAV-062.
// Example: SAV-062/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_insurer_that_answers_late_is_asked_and_never_paid_twice() {
    let world = World::new().await;
    let quote_ref = quote(&world, 1).await;
    world.module.outside().state().insurer.loses_answers = true;
    let unknown = world.approved("BuyPolicy", 2, sale(&quote_ref)).await;
    assert!(unknown.unwrap_err().starts_with("unknown"));
    assert_eq!(state_of(&world), "buying");
    assert_eq!(booked(&world), (0, 0));
    world.module.outside().state().insurer.loses_answers = false;
    run(&world).await;
    run(&world).await;
    assert_eq!(state_of(&world), "active");
    assert_eq!(booked(&world), (1, 5000));
    assert_eq!(world.module.outside().state().insurer.purchases, 1);
    assert_eq!(told(&world, "policyBought"), "1");
}

// Verifies: SAV-062.
#[tokio::test(flavor = "multi_thread")]
async fn another_price_books_nothing_and_a_refusal_frees_the_money() {
    let world = World::new().await;
    world.module.outside().state().insurer.price = 6000;
    let quote_ref = quote(&world, 1).await;
    let answer = world
        .approved("BuyPolicy", 2, sale(&quote_ref))
        .await
        .unwrap();
    assert_eq!(answer["policy"]["state"], "SAVINGS_POLICY_STATE_BUYING");
    run(&world).await;
    assert_eq!(booked(&world), (0, 0));
    assert_eq!(world.module.outside().state().staff.len(), 1);

    let world = World::new().await;
    world.module.outside().state().insurer.buys_as = CoverState::Refused;
    let quote_ref = quote(&world, 1).await;
    let answer = world
        .approved("BuyPolicy", 2, sale(&quote_ref))
        .await
        .unwrap();
    assert_eq!(answer["policy"]["state"], "SAVINGS_POLICY_STATE_REJECTED");
    assert_eq!(booked(&world), (0, 0));
    assert!(world.module.outside().state().reserved.is_empty());
}

fn due(world: &World) {
    world.module.outside().state().today = jiff::civil::date(2027, 1, 1);
}

// Verifies: SAV-063.
#[tokio::test(flavor = "multi_thread")]
async fn a_premium_renews_only_with_consent_and_once_for_its_date() {
    let world = World::new().await;
    let policy = bought(&world).await;
    due(&world);
    run(&world).await;
    run(&world).await;
    assert_eq!(booked(&world), (1, 5000), "no consent, no premium");
    assert_eq!(told(&world, "premiumFailed"), "1");
    let consent = json!({"policyId": policy, "autoRenew": true});
    let refused = world.me("SetAutoRenew", 3, consent.clone()).await;
    assert_eq!(refused.unwrap_err(), "WLT-0012");
    world.approved("SetAutoRenew", 4, consent).await.unwrap();
    run(&world).await;
    run(&world).await;
    assert_eq!(booked(&world), (2, 10_000));
    let end = json!({"policyId": policy, "autoRenew": false});
    world.me("SetAutoRenew", 5, end).await.unwrap();
    assert!(world.module.outside().state().mandates.is_empty());
    world.module.outside().state().today = jiff::civil::date(2027, 2, 1);
    run(&world).await;
    assert_eq!(booked(&world), (2, 10_000), "ended with a session");
}

// Verifies: SAV-063, SAV-064.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancellation_waits_for_a_premium_on_its_way_and_stops_the_next() {
    let world = World::new().await;
    let policy = bought(&world).await;
    let consent = json!({"policyId": policy, "autoRenew": true});
    world.approved("SetAutoRenew", 3, consent).await.unwrap();
    due(&world);
    world.module.outside().state().insurer.loses_answers = true;
    run(&world).await;
    let cancel = json!({"policyId": policy});
    let waiting = world.approved("CancelPolicy", 4, cancel.clone()).await;
    assert_eq!(waiting.unwrap_err(), "WLT-2023");
    world.module.outside().state().insurer.loses_answers = false;
    run(&world).await;
    assert_eq!(booked(&world), (2, 10_000));
    let done = world.approved("CancelPolicy", 5, cancel).await.unwrap();
    assert_eq!(done["policy"]["state"], "SAVINGS_POLICY_STATE_CANCELLED");
    assert!(world.module.outside().state().mandates.is_empty());
    world.module.outside().state().today = jiff::civil::date(2027, 2, 1);
    run(&world).await;
    assert_eq!(booked(&world), (2, 10_000));
}

fn paid(reference: InsurerReference, payment_ref: &str, units: i64) -> InsurerPayment {
    InsurerPayment {
        payment_ref: payment_ref.to_owned(),
        reference,
        amount: xaf(units),
    }
}

// Verifies: SAV-065.
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_is_sent_once_and_paid_once_to_its_holder() {
    let world = World::new().await;
    let policy = bought(&world).await;
    let request = json!({"policyId": policy, "eventDate": "2026-12-01",
        "answersRef": "nte_01m8qedc00e008000000000001", "photoRefs": []});
    let other = world.stranger("FileClaim", 3, request.clone()).await;
    assert_eq!(other.unwrap_err(), "WLT-0004");
    let answer = world.me("FileClaim", 4, request.clone()).await.unwrap();
    assert_eq!(world.me("FileClaim", 4, request).await.unwrap(), answer);
    let claim = answer["claim"]["id"].as_str().unwrap().to_owned();
    let of = || InsurerReference::Claim(claim.clone());
    let mut context = world.context();
    let early = world
        .module
        .insurer_paid(&mut context, paid(of(), "p1", 700));
    assert!(early.await.is_err(), "not decided: delivered again");
    world
        .module
        .outside()
        .state()
        .insurer
        .decide(&claim, ClaimReport::Accepted, Some(700));
    for payment in [
        paid(of(), "p0", 900),
        paid(of(), "p1", 700),
        paid(of(), "p1", 700),
        paid(of(), "p2", 700),
        paid(of(), "p1", 900),
    ] {
        world
            .module
            .insurer_paid(&mut context, payment)
            .await
            .unwrap();
    }
    assert_eq!(booked(&world), (1, 5000 - 700));
    assert_eq!(world.module.outside().state().insurer.files, 1);
    let kept = world
        .db
        .ask("SELECT string_agg(state, ',' ORDER BY payment_ref) FROM savings.insurer_payment");
    assert_eq!(kept, "held,paid,held");
    let state = world.db.ask("SELECT state FROM savings.claim");
    assert_eq!(state, "paid");
}

// Verifies: SAV-062, SAV-063.
#[tokio::test(flavor = "multi_thread")]
async fn the_role_of_the_module_writes_no_insurance_row_itself() {
    let world = World::new().await;
    for statement in [
        "INSERT INTO savings.premium VALUES (NULL, NULL, NULL, 1, 'paid')",
        "UPDATE savings.policy SET state = 'active'",
        "UPDATE savings.claim SET state = 'paid'",
        "INSERT INTO savings.insurer_payment (payment_ref) VALUES ('x')",
        "UPDATE savings.quote SET premium = 1",
    ] {
        let refused = world.db.psql("savings", &[statement]).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_claim_for_a_day_without_cover_or_on_a_decided_claim_is_refused() {
    let world = World::new().await;
    let policy = bought(&world).await;
    let file = |date: &str| {
        json!({"policyId": policy, "eventDate": date,
            "answersRef": "nte_01m8qedc00e008000000000001", "photoRefs": []})
    };
    let stored = "SELECT coalesce(string_agg(c::text, ';' ORDER BY c.id), '') \
                  FROM savings.claim AS c";
    // Verifies: SAV-065, VER-005.
    for (key, date) in [(3, "2020-01-01"), (4, "2035-01-01")] {
        let before = told(&world, "claimChanged");
        let refused = world.me("FileClaim", key, file(date)).await;
        assert_eq!(refused.unwrap_err(), "WLT-2022", "{date}");
        assert_eq!(world.db.ask(stored), "", "{date}");
        assert_eq!(told(&world, "claimChanged"), before, "{date}");
        assert_eq!(world.module.outside().state().insurer.files, 0, "{date}");
    }

    let answer = world.me("FileClaim", 5, file("2026-12-01")).await.unwrap();
    let claim = answer["claim"]["id"].as_str().unwrap().to_owned();
    let mut context = world.context();
    world
        .module
        .outside()
        .state()
        .insurer
        .decide(&claim, ClaimReport::Accepted, Some(700));
    let money = paid(InsurerReference::Claim(claim.clone()), "p1", 700);
    world
        .module
        .insurer_paid(&mut context, money)
        .await
        .unwrap();
    let before = (world.db.ask(stored), told(&world, "claimChanged"));
    let more = json!({"claimId": claim, "answersRef": "nte_01m8qedc00e008000000000001",
        "photoRefs": []});
    let refused = world.me("AnswerClaim", 6, more).await;
    assert_eq!(refused.unwrap_err(), "WLT-2022");
    assert_eq!((world.db.ask(stored), told(&world, "claimChanged")), before);
}
