// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Details to receive money, top-up quotes and mini statements.

use accounts::*;
use kit_contract::Caller;
use kit_contract::testing::PERSON;
use kit_ids::{BankAccountId, ReportId, WalletId};

use crate::desk::Look;
use crate::world::*;

async fn shared(world: &World, amount: Option<(&str, i64)>) -> Result<String, String> {
    let request = ShareRequest {
        account_id: entity(WALLET),
        amount: amount.map(|(currency, minor)| money(currency, minor)),
    };
    let admitted = ask::<op::Share>(Caller::Customer);
    let mut context = world.context();
    let done = world.module.share(&mut context, &admitted, request).await;
    done.map(|done| done.receive_code.reveal_for(&Look).clone())
        .map_err(refusal)
}

async fn top_up(
    world: &World,
    key: u32,
    direction: AccountTopUpDirection,
    amount: (&str, i64),
) -> Result<PrepareTopUpResponse, String> {
    let request = PrepareTopUpRequest {
        wallet_id: WalletId::parse(WALLET).unwrap(),
        bank_account_id: BankAccountId::parse(BANK).unwrap(),
        direction,
        amount: money(amount.0, amount.1),
    };
    let admitted = keyed_call::<op::PrepareTopUp>(Caller::Customer, key);
    let mut context = world.context();
    let done = world
        .module
        .prepare_top_up(&mut context, &admitted, request)
        .await;
    done.map_err(refusal)
}

use AccountTopUpDirection::{ToBank, ToWallet};

// Verifies: ACC-060 (S), ACC-060 (I).
#[tokio::test]
async fn only_a_holder_gives_the_details_of_an_account_that_can_receive() {
    let world = World::new().await;
    world.wallet().await;
    assert_eq!(shared(&world, None).await.unwrap(), "WR:DEMO:582930471655");
    let asked = shared(&world, Some(("XAF", 50_000))).await;
    assert_eq!(asked.unwrap(), "WR:DEMO:582930471655:50000:XAF");
    for amount in [("XAF", 0), ("XAF", -1), ("KWD", 5)] {
        assert_eq!(shared(&world, Some(amount)).await.unwrap_err(), "WLT-0002");
    }
    // A number with a sign that divides the code would be read as an amount.
    "5829:1:XAF".clone_into(&mut world.desk.state().number);
    assert_eq!(shared(&world, None).await.unwrap_err(), "WLT-0010");
    world.desk.state().receives = false;
    assert_eq!(shared(&world, None).await.unwrap_err(), "WLT-1753");
    for (right, code) in [
        (AccountRight::JointHolder, None),
        (AccountRight::Guardian, Some("WLT-1754")),
        (AccountRight::Viewer, Some("WLT-1754")),
    ] {
        let world = World::new().await;
        let relation = Some("rel_01m8qedc00e008000000000001");
        world
            .held(PERSON, WALLET, AccountKind::Wallet, "XAF", right, relation)
            .await;
        assert_eq!(shared(&world, None).await.err().as_deref(), code);
    }
}

// Verifies: ACC-061 (S), ACC-061 (I), ACC-005 (F).
// Example: ACC-005/a (I).
#[tokio::test]
async fn a_top_up_needs_a_source_that_is_young_and_usable() {
    let world = World::new().await;
    world.wallet().await;
    world.bank_core();
    world.bank(1);
    let done = top_up(&world, 1, ToWallet, ("XAF", 20_000)).await.unwrap();
    assert_eq!(done.total, money("XAF", 20_000));
    assert_eq!(world.desk.state().done, ["top_up core-1"]);
    for amount in [("XAF", 0), ("XAF", -5), ("KWD", 5)] {
        let done = top_up(&world, 2, ToWallet, amount).await;
        assert_eq!(done.unwrap_err(), "WLT-0002");
    }
    // The answer of the core is 20 minutes old.
    let mut old = reading("XAF", 9900, 10_000);
    old.as_of = at("2026-12-01T08:55:04.120Z");
    world
        .fakes
        .state()
        .balances
        .insert("core-1".to_owned(), old);
    let done = top_up(&world, 3, ToWallet, ("XAF", 1)).await;
    assert_eq!(done.unwrap_err(), "WLT-1751");
    // The wallet is young: money can go the other way.
    assert!(top_up(&world, 4, ToBank, ("XAF", 1)).await.is_ok());
    world.dormant();
    for direction in [ToWallet, ToBank] {
        let done = top_up(&world, 5, direction, ("XAF", 1)).await;
        assert_eq!(done.unwrap_err(), "WLT-1753");
    }
    assert_eq!(world.desk.state().done.len(), 2);
}

// Verifies: ACC-062 (F), ACC-061 (I).
#[tokio::test]
async fn a_repeated_top_up_asks_for_no_second_quote() {
    let world = World::new().await;
    world.wallet().await;
    world.bank_core();
    world.bank(1);
    // Nobody answers: nothing is kept, and the same key can ask again.
    world.desk.state().down = vec!["top_up"];
    let done = top_up(&world, 1, ToWallet, ("XAF", 200)).await;
    assert_eq!(done.unwrap_err(), "WLT-0010");
    world.desk.state().down.clear();
    let first = top_up(&world, 1, ToWallet, ("XAF", 200)).await.unwrap();
    // The core has gone, and the customer presses again.
    world.fakes.state().balances.remove("core-1");
    let again = top_up(&world, 1, ToWallet, ("XAF", 200)).await.unwrap();
    assert_eq!(first.quote_id, again.quote_id);
    assert_eq!(world.desk.state().done.len(), 1);
    // Another content under the key, and a quote for something else.
    let other = top_up(&world, 1, ToWallet, ("XAF", 201)).await;
    assert_eq!(other.unwrap_err(), "WLT-0007");
    world.desk.state().other_amount = Some(1);
    world.bank_core();
    let other = top_up(&world, 2, ToWallet, ("XAF", 200)).await;
    assert_eq!(other.unwrap_err(), "WLT-0010");
}

// Verifies: ACC-066 (I), ACC-066 (S).
// Example: ACC-066/a (I).
#[tokio::test]
async fn a_day_has_three_mini_statements_of_five_lines() {
    let world = World::new().await;
    world.wallet().await;
    let mut items = Vec::new();
    for n in 1..=7 {
        let mut one = item(&format!("line_{n}"), Some(n), AccountEntryState::Completed);
        one.amount = money("XAF", i64::from(n));
        one.payee_name = Some("Test Person".to_owned());
        let when = at(&format!("2026-11-{:02}T10:00:00.000Z", 10 + n));
        (one.booked_at, one.created_at) = (Some(when), when);
        items.push(one);
    }
    world.seen(WALLET, &items).await;
    // Two at one moment take two places.
    let (one, two) = tokio::join!(world.mini(1), world.mini(2));
    assert_eq!((one.as_str(), two.as_str()), ("", ""));
    // A repeat of a key is no other one.
    assert_eq!(world.mini(1).await, "");
    assert_eq!(world.mini(3).await, "");
    assert_eq!(world.mini(4).await, "WLT-1757");
    assert_eq!(world.events("miniStatementRequested"), 3);
    let id = world.db.ask("SELECT id FROM accounts.mini WHERE place = 1");
    let id = ReportId::parse(&id).unwrap();
    let mut context = world.context();
    let lines = world.module.mini_lines(&mut context, &id).await.unwrap();
    let amounts: Vec<i64> = lines.iter().map(|l| l.amount.minor_units()).collect();
    assert_eq!(amounts, [7, 6, 5, 4, 3]);
    world.wait(86_400);
    assert_eq!(world.mini(4).await, "");
}
