// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The name check: nothing but a match of these details, made in time, is taken as a yes.

use core::time::Duration;

use serde_json::{Value, json};
use transfers::*;

use crate::world::*;

fn account(number: &str) -> Value {
    json!({"bankAccount": {"bankCode": "BANKA", "number": number}})
}

/// A payment with this typed name, and the check that the sender accepted.
fn to(receiver: Value, name: &str, accepted: Option<&str>) -> Value {
    let mut body = payment(receiver, 500);
    if let Some(fields) = body.as_object_mut() {
        fields.insert("name".to_owned(), name.into());
        if let Some(id) = accepted {
            fields.insert("acceptedCheckId".to_owned(), id.into());
        }
    }
    body
}

async fn checked(world: &World, key: u32, receiver: Value, name: &str) -> TransferNameCheck {
    let asked = json!({"receiver": receiver, "name": name});
    world.check(key, asked).await.unwrap().check
}

fn asked(world: &World) -> usize {
    let calls = world.around.state().calls.clone();
    calls.iter().filter(|c| **c == "check_payee").count()
}

fn warned(answer: &PrepareResponse) -> Vec<String> {
    answer.warnings.iter().map(|c| text(c).to_owned()).collect()
}

// Verifies: TRF-012.
// Example: TRF-012/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_differs_is_confirmed_by_the_check_that_was_shown() {
    let world = World::new().await;
    let receiver = account("100200301");
    let near = "Abeb Bekele";
    let first = world.prepare(1, to(receiver.clone(), near, None)).await;
    assert_eq!(code(first), "WLT-1804");
    assert_eq!(world.count("prepared"), 0);
    let shown = checked(&world, 2, receiver.clone(), near).await;
    assert_eq!(shown.result, TransferNameResult::CloseMatch);
    assert!(shown.correct_name.is_some());
    // A made-up check is not the one that was shown.
    let other = "00000000-0000-4000-8000-000000000999";
    let made_up = world
        .prepare(3, to(receiver.clone(), near, Some(other)))
        .await;
    assert_eq!(code(made_up), "WLT-1804");
    let accepted = shown.check_id.as_str().to_owned();
    let paid = world.prepare(4, to(receiver.clone(), near, Some(&accepted)));
    let paid = paid.await.unwrap();
    assert_eq!(warned(&paid), ["name_differs"]);
    let evidence = "SELECT c.result || ' ' || p.confirmed FROM transfer.prepared p \
         JOIN transfer.name_check c ON c.id = p.check_id";
    assert_eq!(world.db.ask(evidence), "close_match true");
    // Another name after the confirmation is another check.
    let changed = to(receiver, "Zed Other", Some(&accepted));
    assert_eq!(code(world.prepare(5, changed).await), "WLT-1804");
    assert_eq!(world.count("prepared"), 1);
}

// Verifies: TRF-013 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_does_not_match_at_all_never_shows_the_right_one() {
    let world = World::new().await;
    let shown = checked(&world, 1, account("100200301"), "Zed Other").await;
    assert_eq!(shown.result, TransferNameResult::NoMatch);
    assert!(shown.correct_name.is_none());
    let own = checked(&world, 2, json!({ "phone": phone(1) }), "Zed Other").await;
    assert_eq!(own.result, TransferNameResult::NoMatch);
    assert!(own.correct_name.is_none());
}

/// Moves every stored check behind the longest age that the settings allow.
fn age(world: &World) {
    // The table is closed to changes, so its owner opens it for this one.
    world.owner(
        "ALTER TABLE transfer.name_check DISABLE TRIGGER USER; \
         UPDATE transfer.name_check SET checked_at = checked_at - interval '800 days'; \
         ALTER TABLE transfer.name_check ENABLE TRIGGER USER",
    );
}

// Verifies: TRF-011 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_check_counts_for_its_details_and_its_time_only() {
    let world = World::new().await;
    let near = "Abeb Bekele";
    let first = checked(&world, 1, account("100200301"), near).await;
    let again = checked(&world, 2, account("100200301"), near).await;
    assert_eq!(
        (first.check_id.as_str(), asked(&world)),
        (again.check_id.as_str(), 1)
    );
    // The confirmation of one account is nothing for another one.
    let other = to(account("100200303"), near, Some(first.check_id.as_str()));
    assert_eq!(code(world.prepare(3, other).await), "WLT-1804");
    assert_eq!(asked(&world), 2);
    // Past its age the same details are asked again.
    age(&world);
    let late = checked(&world, 4, account("100200301"), near).await;
    assert_eq!(asked(&world), 3);
    assert_ne!(late.check_id.as_str(), first.check_id.as_str());
    let old = to(account("100200301"), near, Some(first.check_id.as_str()));
    assert_eq!(code(world.prepare(5, old).await), "WLT-1804");
    assert_eq!(world.count("prepared"), 0);
}

fn silent(world: &World, names: Names) {
    let mut state = world.around.state();
    state.names = names;
    state.rules.check_timeout = Duration::from_millis(100);
}

// Verifies: TRF-015.
// Example: TRF-015/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn no_answer_is_told_and_never_taken_as_a_match() {
    let world = World::new().await;
    for (key, names, number) in [
        (1, Names::Silent, "100200301"),
        (2, Names::Down, "100200303"),
    ] {
        silent(&world, names);
        let paid = world
            .prepare(key, payment(account(number), 500))
            .await
            .unwrap();
        assert_eq!(paid.check.unwrap().result, TransferNameResult::Timeout);
        assert!(
            paid.warnings
                .iter()
                .any(|c| text(c) == "name_check_timeout")
        );
    }
    world.around.state().rules.stop_on_timeout = true;
    let stopped = world.prepare(3, payment(account("100200305"), 500)).await;
    assert_eq!(code(stopped), "WLT-1805");
    assert_eq!(world.count("prepared"), 2);
}

// Verifies: TRF-012, TRF-015 (F).
#[tokio::test(flavor = "multi_thread")]
async fn no_answer_does_not_wash_away_a_mismatch() {
    let world = World::new().await;
    let first = checked(&world, 1, account("100200301"), "Zed Other").await;
    silent(&world, Names::Silent);
    age(&world);
    let later = world.prepare(2, to(account("100200301"), "Zed Other", None));
    assert_eq!(code(later.await), "WLT-1804");
    let kept = checked(&world, 3, account("100200301"), "Zed Other").await;
    assert_eq!(kept.result, TransferNameResult::NoMatch);
    assert_eq!(kept.check_id.as_str(), first.check_id.as_str());
}

// Verifies: TRF-011 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_bank_that_offers_no_check_is_named_as_such() {
    let world = World::new().await;
    world.around.state().names = Names::Offers;
    let paid = world
        .prepare(1, payment(account("100200301"), 500))
        .await
        .unwrap();
    assert_eq!(
        paid.check.as_ref().unwrap().result,
        TransferNameResult::NotPossible
    );
    assert_eq!(warned(&paid), ["name_not_checked"]);
}

// Verifies: TRF-084 (C, F).
#[tokio::test(flavor = "multi_thread")]
async fn a_reported_account_gets_nothing_and_a_silent_register_is_never_clean() {
    let world = World::new().await;
    world.around.state().names = Names::Offers;
    for (key, said) in [(1, Reported::Confirmed), (2, Reported::Suspected)] {
        world.around.state().reported = Some(said);
        let refused = world.prepare(key, payment(account("100200301"), 500)).await;
        assert_eq!(code(refused), "WLT-1806");
    }
    assert_eq!(world.count("prepared"), 0);
    world.around.state().reported = None;
    let unknown = payment(account("100200301"), 500);
    let paid = world.prepare(3, unknown.clone()).await.unwrap();
    let warning = ["name_not_checked", "account_not_looked_up"];
    assert_eq!(warned(&paid), warning);
    // The repeat says the same, although the register answers by now.
    world.around.state().reported = Some(Reported::NoEntry);
    let again = world.prepare(3, unknown.clone()).await.unwrap();
    assert_eq!(warned(&again), warning);
    let clean = world.prepare(4, unknown).await.unwrap();
    assert_eq!(warned(&clean), ["name_not_checked"]);
}
