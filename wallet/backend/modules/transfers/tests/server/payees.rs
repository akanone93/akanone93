// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payees and finding the receiver, with what somebody might try against them.

use std::sync::Arc;

use kit_contract::Caller;
use serde_json::{Value, json};
use tokio::task::JoinSet;
use transfers::*;

use crate::world::*;

async fn listed(world: &World, key: u32) -> Vec<TransferPayee> {
    let mut context = world.context();
    let admitted = admitted::<op::ListPayees>(Caller::Customer, key);
    let asked = request(json!({}));
    let answer = world.module.list_payees(&mut context, &admitted, asked);
    answer.await.unwrap().payees
}

// Verifies: TRF-001 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_payee_of_a_payment_is_listed_only_after_it_is_saved() {
    let world = World::new().await;
    let receiver = json!({ "phone": phone(1) });
    let quoted = world
        .prepare(1, payment(receiver.clone(), 500))
        .await
        .unwrap();
    assert_eq!(world.count("payee"), 1);
    assert_eq!(listed(&world, 2).await.len(), 0);
    let added = world.add(3, json!({"receiver": receiver, "nickname": "Friend"}));
    let added = added.await.unwrap().payee;
    assert_eq!(Some(added.id), quoted.payee_id);
    assert!(added.saved && added.nickname.is_some());
    assert_eq!(listed(&world, 4).await.len(), 1);
}

// Verifies: TRF-002.
// Example: TRF-002/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn two_adds_at_once_make_one_payee() {
    let world = World::new().await;
    let receiver = json!({"receiver": {"walletNumber": "100000000002"}});
    let (first, second) = tokio::join!(
        world.add(1, receiver.clone()),
        world.add(2, receiver.clone())
    );
    assert_eq!(first.unwrap().payee.id, second.unwrap().payee.id);
    assert_eq!(world.count("payee"), 1);
}

// Verifies: TRF-007.
// Example: TRF-007/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn unknown_hidden_and_blocking_get_one_answer_by_the_same_steps() {
    let world = World::new().await;
    world.owner(&format!(
        "INSERT INTO transfer.preference (party_id, findable_by) VALUES ('{HIDDEN}', 'nobody'), \
         ('{BOB}', 'known')"
    ));
    let mut seen = Vec::new();
    // Unknown, set to nobody, set to known without a payment, and then blocking.
    for (key, number) in [(1, 9), (2, 2), (3, 1), (4, 1)] {
        if key == 4 {
            world.owner(&format!(
                "UPDATE transfer.preference SET findable_by = 'everyone' WHERE party_id = \
                 '{BOB}'; INSERT INTO transfer.sender_block (party_id, blocked_party_id) VALUES \
                 ('{BOB}', '{ME}')"
            ));
        }
        world.around.state().calls.clear();
        let refused = naming(world.resolve(key, json!({ "phone": phone(number) })).await);
        let calls = world.around.state().calls.clone();
        seen.push((refused, calls));
    }
    for (refused, calls) in &seen {
        assert_eq!(refused.0, "WLT-1800");
        assert_eq!(refused.1, ["bank_account", "claim_transfer"]);
        assert_eq!(calls, &["by_phone", "resolve_alias"]);
    }
    // What the institution offers now, and not a list of the program.
    world.around.state().rules.ways = kit_errors::Names::of(["code"]).unwrap();
    for (key, number) in [(5, 9), (6, 2)] {
        let refused = naming(world.resolve(key, json!({ "phone": phone(number) })).await);
        assert_eq!(refused, ("WLT-1800".to_owned(), vec!["code"]));
    }
}

// Verifies: TRF-008.
// Example: TRF-008/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_eleventh_number_of_an_hour_is_refused_and_told() {
    let world = World::new().await;
    for n in 0..10_u32 {
        let number = format!("+9999220000{n:02}");
        let refused = code(world.resolve(n + 1, json!({ "phone": number })).await);
        assert_eq!(refused, "WLT-1800");
    }
    world.around.state().calls.clear();
    let eleventh = world.resolve(20, json!({ "phone": "+999922000099" }));
    assert_eq!(code(eleventh.await), "WLT-1802");
    // Nobody was asked, and a wallet number counts in the same way.
    assert_eq!(world.around.state().calls.len(), 0);
    let number = world.resolve(21, json!({"walletNumber": "100000000002"}));
    assert_eq!(code(number.await), "WLT-1802");
    // A number that was counted already is free.
    let again = world.resolve(22, json!({ "phone": "+999922000003" }));
    assert_eq!(code(again.await), "WLT-1800");
    assert_eq!(world.count("lookup"), 10);
    let told = "SELECT count(*) FROM transfer.kit_outbox o \
         WHERE o::text LIKE '%lookupLimitReached%'";
    assert_eq!(world.db.ask(told), "2");
}

// Verifies: TRF-008 (I).
#[tokio::test(flavor = "multi_thread")]
async fn look_ups_side_by_side_do_not_pass_the_limit() {
    let world = Arc::new(World::new().await);
    world.around.state().rules.lookups_per_hour = 3;
    let mut tasks = JoinSet::new();
    for n in 1..=8_u32 {
        let world = Arc::clone(&world);
        tasks.spawn(async move {
            let number = format!("+9999330000{n:02}");
            code(world.resolve(n, json!({ "phone": number })).await)
        });
    }
    let codes = tasks.join_all().await;
    assert_eq!(codes.iter().filter(|c| *c == "WLT-1800").count(), 3);
    assert_eq!(codes.iter().filter(|c| *c == "WLT-1802").count(), 5);
    assert_eq!(world.count("lookup"), 3);
}

// Verifies: TRF-010 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_code_with_a_web_address_is_never_read() {
    let world = World::new().await;
    let addresses = [
        "https://example.org/pay",
        "OWN:100000000002 www.example.org",
        "pay.example.org/100",
        "javascript:alert(1)",
        "HTTP://10.0.0.1",
    ];
    for (key, text) in (1..).zip(addresses) {
        let refused = code(world.resolve(key, json!({ "code": text })).await);
        assert_eq!(refused, "WLT-1803", "{text}");
    }
    assert_eq!(world.around.state().calls.len(), 0);
    let other = world.resolve(10, json!({"code": "something else"}));
    assert_eq!(code(other.await), "WLT-1803");
    let own = world.resolve(11, json!({"code": "OWN:100000000002"}));
    assert_eq!(own.await.unwrap().kind, TransferPayeeKind::Wallet);
}

// Verifies: TRF-006 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_account_is_refused_before_any_check_or_quote() {
    let world = World::new().await;
    for (key, bank, number) in [(1, "NOBANK", "100200301"), (2, "BANKA", "100200300")] {
        let receiver = json!({"bankAccount": {"bankCode": bank, "number": number}});
        let refused = code(world.prepare(key, payment(receiver, 500)).await);
        assert_eq!(refused, "WLT-1801");
    }
    assert_eq!(world.around.state().calls.len(), 0);
    assert_eq!(world.count("payee"), 0);
}

fn move_number(world: &World, to: &str) {
    let mut state = world.around.state();
    state
        .people
        .iter_mut()
        .for_each(|p| p.phones.retain(|n| *n != phone(1)));
    let wallet = state.wallets.iter().find(|w| w.owner == to).cloned();
    state.people.push(Person {
        party_id: to.to_owned(),
        name: "Somebody Else".to_owned(),
        phones: vec![phone(1)],
        wallet,
    });
}

// Verifies: TRF-011, TRF-029 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_number_that_changed_hands_pays_nobody_unseen() {
    let world = World::new().await;
    let receiver = json!({ "phone": phone(1) });
    let added = world
        .add(1, json!({ "receiver": receiver }))
        .await
        .unwrap()
        .payee;
    let saved = json!({ "payeeId": added.id.to_string() });
    world.prepare(2, payment(saved.clone(), 500)).await.unwrap();
    move_number(&world, NEWCOMER);
    let through_saved = world.prepare(3, payment(saved.clone(), 500)).await;
    assert_eq!(code(through_saved), "WLT-1806");
    // Typing the number again finds the new owner, whose name does not match.
    let typed = world.prepare(4, payment(receiver, 500)).await;
    assert_eq!(code(typed), "WLT-1804");
    assert_eq!(world.count("payee"), 1);
    assert_eq!(world.count("prepared"), 1);
}

/// `risk` judges a payment by its receiver, never by the number of a saved payee.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_payee_is_told_with_the_receiver_that_risk_knows() {
    let world = World::new().await;
    let customer = json!({"receiver": {"walletNumber": "100000000002"}});
    world.add(1, customer).await.unwrap();
    let account = json!({"bankAccount": {"bankCode": "BANKA", "number": "100200301"}});
    world.prepare(2, payment(account, 500)).await.unwrap();
    let named = "SELECT count(*) FROM transfer.payee AS p JOIN transfer.kit_outbox AS o \
         ON o.kind LIKE 'transfer.payeeAdded.%' \
         AND o.data::jsonb ->> 'receiverRef' = coalesce(p.target_party_id, p.external_ref)";
    assert_eq!(world.db.ask(named), "2");
}

// Verifies: TRF-003, TRF-013 (S).
#[tokio::test(flavor = "multi_thread")]
async fn no_name_and_no_number_is_stored_or_told() {
    let world = World::new().await;
    let by_phone = json!({ "phone": phone(1) });
    world
        .add(1, json!({"receiver": by_phone, "nickname": "Landlord"}))
        .await
        .unwrap();
    world.prepare(2, payment(by_phone, 500)).await.unwrap();
    let account = json!({"bankAccount": {"bankCode": "BANKA", "number": "100200301"}});
    world.prepare(3, payment(account, 500)).await.ok();
    world
        .resolve(4, json!({"walletNumber": "100000000002"}))
        .await
        .unwrap();
    let dump = [
        "payee",
        "name_check",
        "prepared",
        "lookup",
        "request_key",
        "kit_outbox",
    ]
    .map(|table| {
        let question =
            format!("SELECT coalesce(string_agg(t::text, ' '), '') FROM transfer.{table} t");
        world.db.ask(&question)
    })
    .concat();
    for secret in [
        "Abeba",
        "Bekele",
        "Landlord",
        "999911",
        "100000000002",
        "100200301",
    ] {
        assert!(!dump.contains(secret), "{secret}");
    }
}

// Verifies: TRF-004 (S).
#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_another_party_and_no_other_role_gets_through() {
    let world = World::new().await;
    world.payee(9, NEWCOMER, 2, true);
    let theirs: Value = json!({ "payeeId": payee_id(9) });
    assert_eq!(code(world.resolve(1, theirs.clone()).await), "WLT-0004");
    assert_eq!(
        code(world.prepare(2, payment(theirs.clone(), 500)).await),
        "WLT-0004"
    );
    // Who acts for a shop or a company without the right, and a module: not even a key is kept.
    world.around.state().may_act = Some(false);
    let keys = world.count("request_key");
    world.around.state().calls.clear();
    let mut context = world.context();
    for (caller, wanted) in [
        (Caller::Merchant, "WLT-1318"),
        (Caller::Business, "WLT-1318"),
        (Caller::System, "WLT-0004"),
    ] {
        let admitted = admitted::<op::Prepare>(caller, 3);
        let asked = request(payment(theirs.clone(), 500));
        let refused = world.module.prepare(&mut context, &admitted, asked).await;
        assert_eq!(code(refused), wanted);
    }
    assert_eq!(world.around.state().calls.len(), 0);
    assert_eq!(world.count("request_key"), keys);
}

// Verifies: TRF-002 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_payee_without_a_nickname_is_added_while_no_text_can_be_read() {
    let world = World::new().await;
    world.around.state().notes_down = true;
    let receiver = json!({ "phone": phone(1) });
    let added = world.add(1, json!({"receiver": receiver})).await;
    let added = added.unwrap().payee;
    assert!(added.saved && added.nickname.is_none());
    assert_eq!(world.count("payee"), 1);
}
