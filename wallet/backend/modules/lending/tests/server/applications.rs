// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Applications: refusals, limits, repeats, races and the checks after the submission.

use kit_contract::Caller;
use kit_contract::testing::Ask;
use lending::ports::RiskAnswer;
use lending::product::Product;
use serde_json::{Value, json};

use crate::fakes::{COMPANY, PERSON, WALLET, product, terms};
use crate::world::{World, app, customer, operation};

pub(crate) fn start(code: &str) -> Value {
    json!({"productCode": code, "language": "en"})
}

pub(crate) fn request(id: &str, amount: i64, term: u32) -> Value {
    json!({"applicationId": id, "step": "LENDING_STEP_REQUEST", "term": term, "purposeCode": "stock",
        "amount": {"currencyCode": "XAF", "minorUnits": amount.to_string()},
        "payoutTarget": WALLET})
}

fn answers(id: &str) -> Value {
    json!({"applicationId": id, "step": "LENDING_STEP_ANSWERS",
        "answers": [{"code": "household", "value": "three"}]})
}

fn documents(id: &str) -> Value {
    json!({"applicationId": id, "step": "LENDING_STEP_DOCUMENTS", "documentRefs": ["doc-2"]})
}

pub(crate) fn submit(id: &str) -> Value {
    json!({"applicationId": id, "dataUseConfirmed": true})
}

pub(crate) fn withdraw(id: &str) -> Value {
    json!({"applicationId": id})
}

fn id_of(answer: &Value) -> String {
    answer["application"]["id"].as_str().unwrap().to_owned()
}

fn state_of(answer: &Value) -> &str {
    let state = answer["application"]["state"].as_str().unwrap();
    state.trim_start_matches("LENDING_APPLICATION_STATE_")
}

// Verifies: LND-011, LND-016.
#[tokio::test]
async fn values_and_steps_outside_the_product_are_refused() {
    let world = World::staged("").await;
    let one = app(1);
    for (amount, term, code) in [
        (9_999, 6, "WLT-1952"),
        (1_000_001, 6, "WLT-1952"),
        (i64::MAX, 6, "WLT-1952"),
        (100_000, 2, "WLT-1952"),
        (100_000, 13, "WLT-1952"),
        (100_000, u32::MAX, "WLT-1952"),
        (0, 6, "WLT-1952"),
        (1, 6, "WLT-1952"),
    ] {
        let answer = world.call("SaveStep", request(&one, amount, term)).await;
        assert_eq!(answer.unwrap_err(), code, "{amount} {term}");
    }
    // Currencies with no and with three decimals that are not that of the product.
    for currency in ["JPY", "BHD"] {
        let mut other = request(&one, 100_000, 6);
        other["amount"]["currencyCode"] = json!(currency);
        assert_eq!(world.call("SaveStep", other).await.unwrap_err(), "WLT-1952");
    }
    let mut mixed = answers(&one);
    mixed["term"] = json!(6);
    let unknown = json!({"applicationId": one, "step": "LENDING_STEP_ANSWERS",
        "answers": [{"code": "contacts", "value": "x"}]});
    let twice = json!({"applicationId": one, "step": "LENDING_STEP_DOCUMENTS",
        "documentRefs": ["doc-2", "doc-2"]});
    for wrong in [mixed, unknown, twice] {
        assert_eq!(world.call("SaveStep", wrong).await.unwrap_err(), "WLT-0002");
    }
    // A payout only to what the borrower may use; no answer is no yes.
    for (owns, code) in [(Some(false), "WLT-0002"), (None, "WLT-0010")] {
        world.outside.get().owns_target = owns;
        let answer = world.call("SaveStep", request(&one, 100_000, 6)).await;
        assert_eq!(answer.unwrap_err(), code);
    }
    let mut stale = withdraw(&one);
    stale["etag"] = json!("2");
    let refused = world.call("WithdrawApplication", stale).await;
    assert_eq!(refused.unwrap_err(), "WLT-0006");
    assert_eq!(world.column(1, "version"), "1");
}

// Verifies: LND-005, LND-011.
#[tokio::test]
async fn an_application_keeps_the_version_of_its_start() {
    let world = World::staged("").await;
    let newer = Product {
        version: 2,
        amount_max: 20_000,
        ..product("classic")
    };
    world.outside.change_terms(|t| t.products.push(newer));
    let saved = world.call("SaveStep", request(&app(1), 500_000, 6)).await;
    assert_eq!(saved.unwrap()["application"]["productVersion"], json!(1));
    // A new one gets the new version.
    world
        .call("WithdrawApplication", withdraw(&app(1)))
        .await
        .unwrap();
    let new = world
        .call("StartApplication", start("classic"))
        .await
        .unwrap();
    assert_eq!(new["application"]["productVersion"], json!(2));
    let over = world
        .call("SaveStep", request(&id_of(&new), 500_000, 6))
        .await;
    assert_eq!(over.unwrap_err(), "WLT-1952");
}

// Verifies: LND-017, LND-018.
#[tokio::test]
async fn nobody_reaches_the_application_of_another() {
    let world = World::staged("").await;
    let theirs = app(2);
    let calls = [
        ("GetApplication", withdraw(&theirs)),
        ("SaveStep", request(&theirs, 100_000, 6)),
        ("SubmitApplication", submit(&theirs)),
        ("WithdrawApplication", withdraw(&theirs)),
    ];
    for (name, body) in calls.clone() {
        assert_eq!(
            world.call(name, body).await.unwrap_err(),
            "WLT-0004",
            "{name}"
        );
    }
    // Acting for a company gives no way to a personal application, not even the own one.
    for (name, body) in calls {
        let body_of_mine =
            serde_json::from_str::<Value>(&body.to_string().replace(&theirs, &app(1))).unwrap();
        let ask = Ask::new(operation(name), Caller::Business).unwrap();
        let answer = world.call_as(ask, name, body_of_mine).await;
        assert_eq!(answer.unwrap_err(), "WLT-0004", "{name}");
    }
    // The company owes; only who has the right reaches its application.
    let ask = Ask::new(operation("StartApplication"), Caller::Business).unwrap();
    let company = world
        .call_as(ask, "StartApplication", start("second"))
        .await
        .unwrap();
    assert_eq!(company["application"]["actingFor"], json!(COMPANY));
    let id = id_of(&company);
    // The person without the company does not reach it.
    let alone = world.call("WithdrawApplication", withdraw(&id)).await;
    assert_eq!(alone.unwrap_err(), "WLT-0004");
    world.outside.get().mandated.clear();
    for (name, body) in [
        ("StartApplication", start("classic")),
        ("GetApplication", withdraw(&id)),
        ("SaveStep", answers(&id)),
        ("SubmitApplication", submit(&id)),
        ("WithdrawApplication", withdraw(&id)),
    ] {
        let ask = Ask::new(operation(name), Caller::Business).unwrap();
        let code = world.call_as(ask, name, body).await.unwrap_err();
        assert!(
            code.starts_with("WLT-1") && !code.starts_with("WLT-19"),
            "{name}: {code}"
        );
    }
    assert_eq!(world.count("lending.application"), 3);
}

// Verifies: LND-011.
#[tokio::test(flavor = "multi_thread")]
async fn two_starts_at_the_same_moment_make_one_application() {
    let world = World::staged("").await;
    let (one, two) = tokio::join!(
        world.call("StartApplication", start("second")),
        world.call("StartApplication", start("second")),
    );
    assert_ne!(one.is_ok(), two.is_ok(), "{one:?} {two:?}");
    assert_eq!(one.err().or(two.err()).unwrap(), "WLT-1954");
    // The same intention twice is answered twice with one application.
    world
        .outside
        .change_terms(|t| t.products.push(product("third")));
    let (one, two) = tokio::join!(
        world.keyed(1, "StartApplication", start("third")),
        world.keyed(1, "StartApplication", start("third")),
    );
    assert_eq!(id_of(&one.unwrap()), id_of(&two.unwrap()));
    let other = world.keyed(1, "StartApplication", start("classic")).await;
    assert_eq!(other.unwrap_err(), "WLT-0007");
    assert_eq!(world.count("lending.application"), 4);
}

// Verifies: LND-010, LND-011, LND-013.
// Example: LND-013/a.
#[tokio::test]
async fn submission_needs_every_step_the_confirmation_and_the_consent() {
    let world = World::staged("").await;
    let new = world
        .call("StartApplication", start("second"))
        .await
        .unwrap();
    assert_eq!(new["dataUses"].as_array().unwrap().len(), 3);
    let id = id_of(&new);
    let early = world.call("SubmitApplication", submit(&id)).await;
    assert_eq!(early.unwrap_err(), "WLT-0002");
    let unconfirmed = json!({"applicationId": app(1)});
    let refused = world.call("SubmitApplication", unconfirmed).await;
    assert_eq!(refused.unwrap_err(), "WLT-0002");
    assert_eq!(world.column(1, "state"), "started");
    for (consent, code) in [(Some(false), "WLT-1955"), (None, "WLT-0010")] {
        match consent {
            Some(given) => world.outside.get().consents.insert("bureau_request", given),
            None => world.outside.get().consents.remove("bureau_request"),
        };
        let answer = world.call("SubmitApplication", submit(&app(1))).await;
        assert_eq!(answer.unwrap_err(), code);
        assert_eq!(world.column(1, "state"), "submitted");
    }
    assert!(
        world.outside.get().reports.is_empty(),
        "asked without consent"
    );
    // Nothing is saved after the submission.
    for body in [
        request(&app(1), 100_000, 6),
        answers(&app(1)),
        documents(&app(1)),
    ] {
        assert_eq!(world.call("SaveStep", body).await.unwrap_err(), "WLT-0006");
    }
    world.outside.get().consents.insert("bureau_request", true);
    let done = world
        .call("SubmitApplication", submit(&app(1)))
        .await
        .unwrap();
    assert_eq!(state_of(&done), "CHECKING");
    assert_eq!(world.outside.get().reports.len(), 1);
    let again = world.call("SubmitApplication", submit(&app(1))).await;
    assert_eq!(again.unwrap_err(), "WLT-0006");
    assert_eq!(
        world.count("lending.kit_outbox WHERE subject = 'app_01m8qedc00e008000000000001'"),
        1
    );
}

/// One thing that goes differently with the other parts.
type Change = fn(&mut crate::fakes::State);

/// The other parts as at the start, then changed.
fn reset(world: &World, change: Change) {
    let fresh = crate::fakes::Fakes::default();
    let fresh = fresh.get();
    let mut outside = world.outside.get();
    outside.risk = fresh.risk;
    outside.bureau = fresh.bureau;
    outside.history = fresh.history;
    outside.consents.clone_from(&fresh.consents);
    outside.reports.clear();
    outside.reads = 0;
    change(&mut outside);
}

// Verifies: LND-015, LND-019, LND-025.
// Example: LND-015/a.
// Example: LND-019/a.
#[tokio::test]
async fn an_answer_that_does_not_allow_leads_to_a_person_or_a_refusal() {
    let cases: [(Change, &str, Value, usize, usize); 7] = [
        (
            |s| s.risk = Some(RiskAnswer::Refuse),
            "REFUSED",
            json!(["safety"]),
            0,
            0,
        ),
        (
            |s| s.risk = Some(RiskAnswer::Hold),
            "REVIEW",
            json!(["risk_review"]),
            1,
            1,
        ),
        (
            |s| s.risk = Some(RiskAnswer::Challenge),
            "REVIEW",
            json!(["risk_review"]),
            1,
            1,
        ),
        (|s| s.risk = None, "REVIEW", json!(["risk_review"]), 1, 1),
        (
            |s| s.bureau = None,
            "REVIEW",
            json!(["bureau_unanswered"]),
            1,
            1,
        ),
        (
            |s| s.history = None,
            "REVIEW",
            json!(["history_unanswered"]),
            1,
            1,
        ),
        (
            |s| {
                s.consents.remove("credit_assessment");
            },
            "REVIEW",
            json!(["no_history_consent"]),
            1,
            0,
        ),
    ];
    let world = World::empty().await;
    for (number, (change, state, reasons, reports, reads)) in cases.into_iter().enumerate() {
        reset(&world, change);
        world.by_the_owner("DELETE FROM lending.application");
        world.seed(1, PERSON);
        let done = world
            .call("SubmitApplication", submit(&app(1)))
            .await
            .unwrap();
        assert_eq!(state_of(&done), state, "case {number}");
        assert_eq!(done["application"]["reasonCodes"], reasons, "case {number}");
        let outside = world.outside.get();
        assert_eq!(
            (outside.reports.len(), outside.reads),
            (reports, reads),
            "case {number}"
        );
    }
}

// Verifies: LND-016.
// Example: LND-016/a.
#[tokio::test]
async fn missing_documents_are_named_in_one_message_and_time_ends_the_wait() {
    let world = World::staged("").await;
    let lacking = vec!["identity".to_owned(), "income".to_owned()];
    world.outside.get().missing = Some(lacking.clone());
    world.outside.get().takes_messages = false;
    let waiting = world
        .call("SubmitApplication", submit(&app(1)))
        .await
        .unwrap();
    assert_eq!(state_of(&waiting), "WAITING_DOCUMENTS");
    assert_eq!(waiting["application"]["missingDocuments"], json!(lacking));
    assert_eq!(world.count("lending.notice WHERE NOT sent"), 1);
    world.outside.get().takes_messages = true;
    let mut context = world.context();
    world.module.tidy(&mut context).await.unwrap();
    world.module.tidy(&mut context).await.unwrap();
    assert_eq!(world.outside.get().messages.len(), 1);
    assert_eq!(world.outside.get().messages[0].2, lacking);
    // Only documents may still be saved.
    let fixed = world.call("SaveStep", request(&app(1), 100_000, 6)).await;
    assert_eq!(fixed.unwrap_err(), "WLT-0006");
    world.call("SaveStep", documents(&app(1))).await.unwrap();
    // The lifetime passes: it is expired, takes nothing more and frees the product.
    world.by_the_owner("UPDATE lending.application SET expires_at = now() - interval '1 second'");
    let seen = world
        .call("GetApplication", withdraw(&app(1)))
        .await
        .unwrap();
    assert_eq!(state_of(&seen), "EXPIRED");
    for (name, body) in [
        ("SaveStep", documents(&app(1))),
        ("SubmitApplication", submit(&app(1))),
        ("WithdrawApplication", withdraw(&app(1))),
    ] {
        assert_eq!(
            world.call(name, body).await.unwrap_err(),
            "WLT-0006",
            "{name}"
        );
    }
    world
        .call("StartApplication", start("classic"))
        .await
        .unwrap();
    assert_eq!(world.column(1, "state"), "expired");
    world.module.tidy(&mut context).await.unwrap();
    assert_eq!(world.column(2, "state"), "expired");
}

// Verifies: LND-011, LND-013.
#[tokio::test]
async fn the_database_holds_the_states_and_what_was_asked() {
    let world = World::staged("").await;
    for (statement, why) in [
        ("SET state = 'offered'", "no such change of state"),
        ("SET state = 'submitted'", "check constraint"),
        (
            "SET borrower = party_id, party_id = 'pty_01jv000000e00800000000000g'",
            "stays",
        ),
        ("SET product_version = 2", "stays"),
        ("SET state = 'expired'", "time left"),
    ] {
        let refused = world.by_the_module(&format!("UPDATE lending.application {statement}"));
        assert!(refused.contains(why), "{statement}: {refused}");
    }
    let gone = world.by_the_module("DELETE FROM lending.application");
    assert!(gone.contains("permission denied"), "{gone}");
    world
        .call("SubmitApplication", submit(&app(1)))
        .await
        .unwrap();
    for statement in [
        "SET amount_minor = 1",
        "SET answers = '[]'",
        "SET document_refs = '[]'",
    ] {
        let statement = format!(
            "UPDATE lending.application {statement} WHERE id = '{}'",
            app(1)
        );
        let refused = world.by_the_module(&statement);
        assert!(
            refused.contains("after the submission"),
            "{statement}: {refused}"
        );
    }
}

// Verifies: LND-011.
#[tokio::test]
async fn the_list_is_paged_and_holds_no_values_of_the_person() {
    let world = World::staged("").await;
    let ask = Ask::new(operation("ListApplications"), Caller::Staff).unwrap();
    let page = world
        .call_as(ask.clone(), "ListApplications", json!({"pageSize": 1}))
        .await
        .unwrap();
    assert_eq!(page["nextPageToken"], json!(app(1)));
    let rest = world
        .call_as(ask, "ListApplications", json!({"pageToken": app(1)}))
        .await
        .unwrap();
    assert_eq!(rest["entries"][0]["id"], json!(app(2)));
    assert_eq!(rest.get("nextPageToken"), None);
    for secret in ["two", "doc-1", WALLET] {
        assert!(!page.to_string().contains(secret), "{secret}");
    }
    let customer = customer("GetApplication");
    let own = world
        .call_as(customer, "GetApplication", withdraw(&app(1)))
        .await;
    assert_eq!(own.unwrap()["application"]["id"], json!(app(1)));
    assert_eq!(terms().products.len(), 3);
}
