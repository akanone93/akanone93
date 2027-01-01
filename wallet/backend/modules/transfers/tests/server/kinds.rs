// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The kinds of transfer, repeats, and a movement engine that answers something else.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::world::*;

fn number(n: u32) -> Value {
    json!({ "walletNumber": format!("10000000000{n}") })
}

fn account(bank: &str) -> Value {
    json!({"bankAccount": {"bankCode": bank, "number": "100200301"}})
}

fn moved(world: &World) -> String {
    world
        .around
        .state()
        .asks
        .last()
        .unwrap()
        .movement_type
        .clone()
}

// Verifies: TRF-022 (I).
#[tokio::test(flavor = "multi_thread")]
async fn between_own_wallets_there_is_no_payee_and_no_name_check() {
    let world = World::new().await;
    for (key, wallet, kind) in [(1, 3, "own_transfer"), (2, 4, "fx_conversion")] {
        let paid = world
            .prepare(key, payment(number(wallet), 500))
            .await
            .unwrap();
        assert_eq!(moved(&world), kind);
        assert_eq!((paid.payee_id, paid.warnings.len()), (None, 0));
        assert!(paid.check.is_none());
        let content = paid.quote.content.unwrap();
        assert_eq!(content.act.as_str(), "payment_own");
    }
    assert_eq!((world.count("payee"), world.count("name_check")), (0, 0));
    let itself = world.prepare(3, payment(number(1), 500)).await;
    assert_eq!(code(itself), "WLT-0002");
}

// Verifies: TRF-021, TRF-027, TRF-028.
// Example: TRF-021/a (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_way_follows_the_receiver_the_bank_the_limit_and_the_choice() {
    let world = World::new().await;
    let cases = [
        (1, number(2), 500, "p2p_transfer", false),
        (2, json!({ "phone": phone(5) }), 500, "instant_out", false),
        (3, account("BANKA"), 500, "instant_out", false),
        (4, account("BANKB"), 500, "bank_transfer_out", true),
        (5, account("BANKA"), 2_000_000, "bank_transfer_out", true),
    ];
    for (key, receiver, amount, kind, batch) in cases {
        let paid = world.prepare(key, payment(receiver, amount)).await.unwrap();
        assert_eq!(moved(&world), kind, "{key}");
        assert_eq!(paid.next_batch_date.is_some(), batch, "{key}");
    }
    world.instant(6, false).await;
    let off = world
        .prepare(7, payment(account("BANKA"), 500))
        .await
        .unwrap();
    assert_eq!(moved(&world), "bank_transfer_out");
    assert!(off.warnings.iter().any(|c| text(c) == "next_batch"));
    let mut instant = payment(account("BANKA"), 500);
    if let Some(fields) = instant.as_object_mut() {
        fields.insert("route".to_owned(), "TRANSFER_ROUTE_INSTANT".into());
    }
    assert_eq!(code(world.prepare(8, instant).await), "WLT-1808");
}

// Verifies: TRF-029 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_gets_the_same_quote_and_a_changed_one_is_refused() {
    let world = Arc::new(World::new().await);
    let asked = payment(number(2), 500);
    let (first, second) = tokio::join!(
        world.prepare(1, asked.clone()),
        world.prepare(1, asked.clone())
    );
    let first = first.unwrap();
    assert_eq!(first.quote.quote_id, second.unwrap().quote.quote_id);
    let third = world.prepare(1, asked).await.unwrap();
    assert_eq!(third.quote.quote_id, first.quote.quote_id);
    assert_eq!((world.count("prepared"), world.count("payee")), (1, 1));
    for changed in [payment(number(2), 501), payment(number(3), 500)] {
        assert_eq!(code(world.prepare(1, changed).await), "WLT-0007");
    }
    assert_eq!(world.count("prepared"), 1);
}

// Verifies: TRF-020 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_quote_for_something_else_is_never_shown() {
    let world = World::new().await;
    let good = world.prepare(1, payment(number(2), 500)).await.unwrap();
    assert_eq!(good.quote.amount.minor_units(), 500);
    let hostile = [
        (2, Engine::OtherAmount),
        (3, Engine::OtherReceiver),
        (4, Engine::OldQuote),
        (5, Engine::HiddenCharge),
    ];
    for (key, engine) in hostile {
        world.around.state().engine = engine;
        let refused = world.prepare(key, payment(number(2), 600)).await;
        assert_eq!(code(refused), "WLT-0010", "{key}");
    }
    assert_eq!(world.count("prepared"), 1);
}

// Verifies: TRF-029 (F).
#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_answer_is_asked_again_for_the_same_quote() {
    let world = World::new().await;
    world.around.state().engine = Engine::Unknown;
    let asked = payment(number(2), 500);
    assert_eq!(code(world.prepare(1, asked.clone()).await), "unknown");
    assert_eq!(world.count("prepared"), 0);
    world.around.state().engine = Engine::Carries;
    world.prepare(1, asked).await.unwrap();
    assert_eq!(world.count("prepared"), 1);
    assert_eq!(world.around.state().asks.len(), 2);
}

// Verifies: TRF-021 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_kind_that_movement_does_not_carry_is_refused_whole() {
    let world = World::new().await;
    world.around.state().engine = Engine::OnlyWallets;
    for (key, receiver) in [(1, account("BANKB")), (2, number(4))] {
        let refused = world.prepare(key, payment(receiver, 500)).await;
        assert_eq!(code(refused), "WLT-0013", "{key}");
    }
    assert_eq!(world.count("prepared"), 0);
    world.prepare(3, payment(number(2), 500)).await.unwrap();
}

// Verifies: TRF-020 (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_quote_of_movement_and_its_limit_refusal_come_through_unchanged() {
    let world = World::new().await;
    world.around.state().engine = Engine::Full;
    let told = world
        .prepare(1, payment(number(2), 500))
        .await
        .unwrap()
        .quote;
    assert_eq!(told.commission, Some(told.amount));
    assert!(told.service_step);
    assert_eq!(told.structured_reference.unwrap().as_str(), "INV_7");
    assert_eq!(told.second_person.unwrap().approvers, 1);
    assert_eq!(told.versions.first().unwrap().version, 3);
    world.around.state().engine = Engine::OverLimit;
    let refused = world.prepare(2, payment(number(2), 600)).await;
    assert_eq!(code(refused), "WLT-1201");
    assert_eq!(world.count("prepared"), 1);
}

fn law(world: &World, rules: &[&str]) {
    let read = |rule: &&str| transfers::PartyData::parse(rule).unwrap();
    world.around.state().party_data = rules.iter().map(read).collect();
}

// Verifies: TRF-085 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_to_a_bank_without_the_data_of_the_law_is_never_quoted() {
    let world = World::new().await;
    let bank = || payment(account("BANKA"), 500);
    let missing = async |key| match world.prepare(key, bank()).await {
        Ok(_) => Vec::new(),
        Err(refused) => {
            let (code, names) = naming(Err::<(), _>(refused));
            assert_eq!(code, "WLT-1811");
            names
        }
    };
    // Account and name of both are known; the data of the payer are asked of `parties`.
    let both = "domestic:any:payer.name+payer.account+payer.address+payee.name+payee.account";
    law(&world, &[both]);
    world.around.state().sender_lacks = vec!["payer.address".to_owned()];
    assert_eq!(missing(1).await, ["payer.address"]);
    assert_eq!(world.count("prepared"), 0);
    assert!(
        world.around.state().asks.is_empty(),
        "movement is not asked"
    );
    world.around.state().sender_lacks.clear();
    assert_eq!(missing(2).await, [""; 0]);
    // What nobody asks the customer for is missing, from the amount on that the rule names.
    law(&world, &[both, "instant_out:500:payee.town"]);
    assert_eq!(missing(3).await, ["payee.town"]);
    law(
        &world,
        &[
            both,
            "instant_out:501:payee.town",
            "cross_border:any:payee.town",
        ],
    );
    assert_eq!(missing(4).await, [""; 0]);
    // Between wallets nothing travels to another institution.
    law(&world, &["any:any:payee.town"]);
    assert!(world.prepare(5, payment(number(2), 500)).await.is_ok());
}

/// A payment to an account at a bank under this name.
fn named(name: &str, minor: i64) -> Value {
    let mut body = payment(account("BANKA"), minor);
    let all = body.as_object_mut().unwrap();
    all.insert("name".to_owned(), name.into());
    body
}

// Verifies: CNS-031 (S, E).
#[tokio::test(flavor = "multi_thread")]
async fn with_open_terms_money_goes_only_between_the_own_accounts() {
    let world = World::new().await;
    world.around.state().engine = Engine::TermsOpen;
    world.around.state().names = Names::Offers;
    // To another person, and to a bank account whose typed name is not the own one.
    let other = named("Abeba Bekele", 500);
    for (key, body) in [(1, payment(number(2), 500)), (2, other)] {
        let refused = world.prepare(key, body).await;
        assert_eq!(code(refused), "WLT-1503", "{key}");
    }
    assert_eq!(world.count("prepared"), 0);

    // Between the own wallets, and to the account at a bank that carries the own name.
    world.prepare(3, payment(number(3), 500)).await.unwrap();
    assert!(world.around.state().asks.last().unwrap().own);
    let own = world.around.state().people.first().unwrap().name.clone();
    let mine = named(&own, 700);
    let paid = world.prepare(4, mine.clone()).await.unwrap();
    assert!(world.around.state().asks.last().unwrap().own);
    // A repeat is the same payment and no new question about the name.
    let asked = |world: &World| {
        let state = world.around.state();
        state.calls.iter().filter(|c| **c == "compare_name").count()
    };
    let before = asked(&world);
    let again = world.prepare(4, mine.clone()).await.unwrap();
    assert_eq!(again.quote.quote_id, paid.quote.quote_id);
    assert_eq!(asked(&world), before);
    // Nobody compares the names: then it is not known to be the own account.
    world.around.state().names = Names::Down;
    let refused = world.prepare(5, named(&own, 800)).await;
    assert_eq!(code(refused), "WLT-1503");
}
