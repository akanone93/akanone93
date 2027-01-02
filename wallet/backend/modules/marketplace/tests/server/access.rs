// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on the access to data: codes, scopes, customer numbers and the moment between a
//! check and an answer.

use kit_contract::testing::PERSON;
use kit_ids::PartyId;
use marketplace::MarketScope;
use serde_json::{Value, json};

use crate::world::{NUMBER, World, id, partner};

const NAME: &str = "MARKET_SCOPE_NAME";
const PHONE: &str = "MARKET_SCOPE_PHONE";

fn scopes_request(scopes: &[&str]) -> Value {
    json!({ "miniAppId": id("mna", "0a"), "versionNumber": 1, "scopes": scopes })
}

/// A world whose first mini app may ask for name and phone, and a code for these scopes.
async fn with_code(scopes: &[&str]) -> (World, String) {
    let world = World::new().await;
    world.seed(
        "market.version",
        "UPDATE market.version SET scopes = '{name,phone}'",
    );
    let answer = world
        .customer_does("RequestScopes", 1, scopes_request(scopes))
        .await
        .unwrap();
    let code = answer["code"].as_str().unwrap().to_owned();
    (world, code)
}

async fn exchange(world: &World, key: u32, code: &str) -> Result<Value, String> {
    let request = json!({ "code": code });
    world.partner_does("ExchangeCode", key, request).await
}

async fn profile(world: &World, key: u32, number: &str) -> Result<Value, String> {
    let request = json!({ "customerNo": number });
    world.partner_does("GetProfile", key, request).await
}

fn refused(code: &str) -> Result<Value, String> {
    Err(code.to_owned())
}

// Verifies: MKT-030, MKT-032, MKT-038.
// Example: MKT-030/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_partner_gets_only_what_was_granted_and_a_number_of_its_own() {
    let (world, code) = with_code(&[NAME]).await;
    let first = exchange(&world, 2, &code).await.unwrap();
    assert_eq!(first["profile"], json!({ "name": "A sample name" }));
    let number = first["customerNo"].as_str().unwrap().to_owned();
    assert_eq!(number.len(), 26);
    assert!(!PERSON.contains(&number));
    assert_eq!(exchange(&world, 2, &code).await.unwrap(), first);
    let again = profile(&world, 3, &number).await.unwrap();
    assert_eq!(again["profile"], json!({ "name": "A sample name" }));
    // The same customer at a second partner has another number, and neither can use the
    // number of the other.
    world.as_second_partner();
    assert_eq!(profile(&world, 4, &number).await, refused("WLT-0004"));
    let request = json!({ "miniAppId": id("mna", "0g"), "versionNumber": 1, "scopes": [NAME] });
    let code = world
        .customer_does("RequestScopes", 5, request)
        .await
        .unwrap();
    let other = exchange(&world, 6, code["code"].as_str().unwrap())
        .await
        .unwrap();
    assert_ne!(other["customerNo"], json!(number));
    let code_stored = "SELECT count(*) FROM market.request WHERE answer LIKE '%sample%name%'";
    assert_eq!(world.one(code_stored), "0");
}

// Verifies: MKT-033, SCR-004.
// Example: MKT-033/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_use_of_a_code_takes_its_access() {
    let (world, code) = with_code(&[NAME]).await;
    let number = exchange(&world, 2, &code).await.unwrap()["customerNo"].clone();
    let number = number.as_str().unwrap();
    assert_eq!(exchange(&world, 3, &code).await, refused("WLT-2206"));
    assert_eq!(profile(&world, 4, number).await, refused("WLT-0004"));
    let told = world.others.said().notices.clone();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].1.subject, number);
    // The repeat of the first call gets nothing any more either.
    assert_eq!(exchange(&world, 2, &code).await, refused("WLT-0004"));
}

// Verifies: MKT-033, SCR-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_counts_for_its_partner_until_its_end_and_once_at_the_same_moment() {
    let (world, code) = with_code(&[NAME]).await;
    world.as_second_partner();
    assert_eq!(exchange(&world, 2, &code).await, refused("WLT-2206"));
    let unused = "SELECT count(*) FROM market.access_code WHERE used_at IS NULL";
    assert_eq!(world.one(unused), "1");

    let (world, code) = with_code(&[NAME]).await;
    world.seed(
        "market.access_code",
        "UPDATE market.access_code SET expires_at = transaction_timestamp()",
    );
    assert_eq!(exchange(&world, 2, &code).await, refused("WLT-2206"));

    let (world, code) = with_code(&[NAME]).await;
    let (one, two) = tokio::join!(exchange(&world, 2, &code), exchange(&world, 3, &code));
    let answered = usize::from(one.is_ok()) + usize::from(two.is_ok());
    assert!(answered <= 1, "{one:?} {two:?}");
    let held = "SELECT count(*) FROM market.access_scope WHERE ended_at IS NULL";
    assert_eq!(world.one(held), "0");
}

// Verifies: MKT-031, MKT-034, MKT-036.
// Example: MKT-036/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_scope_that_was_not_approved_or_was_taken_back_gives_nothing() {
    let (world, code) = with_code(&[NAME, PHONE]).await;
    let email = scopes_request(&["MARKET_SCOPE_EMAIL"]);
    let done = world.customer_does("RequestScopes", 8, email).await;
    assert_eq!(done, refused("WLT-2205"));
    // Taken back while the profile is read: left out.
    world.others.said().taken_back.insert(MarketScope::Phone);
    let first = exchange(&world, 2, &code).await.unwrap();
    assert_eq!(first["scopes"], json!([NAME]));
    assert_eq!(first["profile"], json!({ "name": "A sample name" }));
    let number = first["customerNo"].as_str().unwrap();
    // Taken back in the database between the check and the answer: refused.
    let module = world.clone();
    world.others.said().at_check = Some(Box::new(move || {
        module.seed(
            "market.access_scope",
            "UPDATE market.access_scope SET ended_at = transaction_timestamp()",
        );
    }));
    assert_eq!(profile(&world, 3, number).await, refused("WLT-0004"));

    let (world, code) = with_code(&[NAME]).await;
    let number = exchange(&world, 2, &code).await.unwrap()["customerNo"].clone();
    let number = number.as_str().unwrap();
    let person = PartyId::parse(PERSON).unwrap();
    let mut context = world.context();
    for _ in 0..2 {
        let done = world
            .module
            .consent_withdrawn(&mut context, person, partner("0a"), &[MarketScope::Name])
            .await;
        done.unwrap();
    }
    assert_eq!(profile(&world, 3, number).await, refused("WLT-0004"));
    assert_eq!(world.others.said().notices.len(), 1);
    // A deletion that is not confirmed in time alerts staff.
    world.seed(
        "market.access",
        "UPDATE market.access SET deletion_due_at = transaction_timestamp() - interval '1 s'",
    );
    assert_eq!(world.module.deletions_due(&mut context).await.unwrap(), 1);
    assert_eq!(world.others.alerts(), ["deletion_overdue"]);
    let confirm = json!({ "customerNo": number });
    let done = world.partner_does("ConfirmDeletion", 4, confirm).await;
    done.unwrap();
}

// Verifies: MKT-022, MKT-034.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_or_a_customer_out_of_order_gives_nothing() {
    let (world, code) = with_code(&[NAME]).await;
    world.others.said().out_of_order = true;
    assert_eq!(exchange(&world, 2, &code).await, refused("WLT-2206"));
    world.others.said().out_of_order = false;
    world.stopped();
    assert_eq!(exchange(&world, 3, &code).await, refused("WLT-2206"));
    let unused = "SELECT count(*) FROM market.access_code WHERE used_at IS NULL";
    assert_eq!(world.one(unused), "1");
}

// Verifies: MKT-030, MKT-033.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_cannot_widen_an_access_by_hand() {
    let world = World::new().await;
    world.granted();
    let refused = [
        "UPDATE market.access_code SET used_at = NULL".to_owned(),
        "UPDATE market.access_scope SET ended_at = NULL".to_owned(),
        "UPDATE market.access SET customer_no = repeat('b', 26)".to_owned(),
        format!(
            "INSERT INTO market.access_scope (party_id, partner_id, mini_app_id, scope,
             consent_ref, cause_id) VALUES ('{PERSON}', '{}', '{}', 'phone', 'x',
             gen_random_uuid())",
            id("ptn", "0a"),
            id("mna", "0a")
        ),
    ];
    for statement in refused {
        assert!(world.as_module(&statement).is_err(), "{statement}");
    }
    assert_eq!(world.one("SELECT customer_no FROM market.access"), NUMBER);
}

// Verifies: MKT-032, MKT-038. A number that nobody has, a number of another partner's customer
// and a number whose scope was taken back are answered alike: a partner never learns whether a
// customer exists.
#[tokio::test(flavor = "multi_thread")]
async fn a_partner_never_learns_whether_a_customer_exists() {
    let (world, code) = with_code(&[NAME]).await;
    let first = exchange(&world, 2, &code).await.unwrap();
    let number = first["customerNo"].as_str().unwrap().to_owned();
    let nobody = "z".repeat(26);
    let confirm = |number: &str| json!({ "customerNo": number });
    let unknown = world
        .partner_does("ConfirmDeletion", 3, confirm(&nobody))
        .await;
    let known = world
        .partner_does("ConfirmDeletion", 4, confirm(&number))
        .await;
    assert_eq!(unknown, known);
    world.as_second_partner();
    let elsewhere = profile(&world, 5, &number).await;
    assert_eq!(elsewhere, profile(&world, 6, &nobody).await);
    assert_eq!(elsewhere, refused("WLT-0004"));
}

// Verifies: MKT-036.
#[tokio::test]
async fn the_news_of_a_withdrawal_ends_only_what_no_consent_covers_any_more() {
    let (world, code) = with_code(&[NAME]).await;
    let number = exchange(&world, 2, &code).await.unwrap()["customerNo"].clone();
    let number = number.as_str().unwrap();
    let person = PartyId::parse(PERSON).unwrap();
    let mut context = world.context();
    let open = "SELECT count(*) FROM market.access_scope WHERE ended_at IS NULL";
    // Another record covers everything still.
    let done = world
        .module
        .consent_ended(&mut context, person, partner("0a"));
    done.await.unwrap();
    assert_eq!(world.db.ask(open), "1");
    assert!(profile(&world, 3, number).await.is_ok());
    world.others.said().withheld.insert(MarketScope::Name);
    for _ in 0..2 {
        let done = world
            .module
            .consent_ended(&mut context, person, partner("0a"));
        done.await.unwrap();
    }
    assert_eq!(world.db.ask(open), "0");
    assert_eq!(world.others.said().notices.len(), 1);
}
