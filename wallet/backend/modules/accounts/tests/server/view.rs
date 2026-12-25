// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The combined view: what is shown, how old it is and what counts.

use core::time::Duration;

use accounts::*;
use kit_contract::Caller;
use kit_contract::testing::{OTHER_PERSON, PERSON};
use kit_money::Rate;

use crate::world::*;

const LOAN: &str = "lon_01m8qedc00e008000000000001";
const SECOND_WALLET: &str = "wal_01m8qedc00e008000000000002";
const DOLLARS: &str = "wal_01m8qedc00e008000000000003";
const SHARED: &str = "wal_01m8qedc00e008000000000004";

fn balance(world: &World, id: &str, currency: &str, minor: i64) {
    let value = reading(currency, minor, minor);
    world.fakes.state().balances.insert(id.to_owned(), value);
}

fn find<'a>(list: &'a ListResponse, id: &str) -> &'a Account {
    list.accounts.iter().find(|a| a.id == entity(id)).unwrap()
}

// Verifies: ACC-001, ACC-003, ACC-008.
// Example: ACC-008/a.
#[tokio::test(flavor = "multi_thread")]
async fn totals_count_only_what_the_person_owns_per_currency() {
    let world = World::new().await;
    world.wallet().await;
    world
        .linked(PERSON, SECOND_WALLET, AccountKind::Wallet, "XAF")
        .await;
    world
        .linked(PERSON, DOLLARS, AccountKind::Wallet, "USD")
        .await;
    world.linked(PERSON, LOAN, AccountKind::Loan, "XAF").await;
    world
        .held(
            PERSON,
            SHARED,
            AccountKind::Wallet,
            "XAF",
            AccountRight::Viewer,
            None,
        )
        .await;
    world.bank(1);
    let other = "wal_01m8qedc00e008000000000009";
    world
        .linked(OTHER_PERSON, other, AccountKind::Wallet, "XAF")
        .await;
    balance(&world, SECOND_WALLET, "XAF", 100);
    balance(&world, DOLLARS, "USD", 2000);
    balance(&world, SHARED, "XAF", 1_000_000);
    balance(&world, other, "XAF", 5_000_000);
    balance(&world, "core-1", "XAF", 7);
    let list = world.list(false).await;
    // Grouped by kind, each with its right, status and masked number; nobody else's.
    let kinds: Vec<_> = list.accounts.iter().map(|a| a.kind.code()).collect();
    let mut sorted = kinds.clone();
    sorted.sort_unstable();
    assert_eq!(kinds, sorted);
    assert_eq!(list.accounts.len(), 6);
    assert!(list.accounts.iter().all(|a| a.id != entity(other)));
    let bank = find(&list, BANK);
    assert_eq!(format!("{:?}", bank.right), "Owner");
    assert_eq!(format!("{:?}", bank.status), "Active");
    assert_eq!(bank.reading.as_ref().unwrap().as_of, Some(at(NOW)));
    // Own wallets and the bank account; no loan and no viewed wallet.
    assert_eq!(
        list.totals,
        [money("USD", 2000), money("XAF", 9900 + 100 + 7)]
    );
    assert_eq!(list.as_of, at(NOW));
}

// Verifies: ACC-004, ACC-005, ACC-006.
// Example: ACC-004/a, ACC-005/a, ACC-006/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_source_that_does_not_answer_is_never_a_zero() {
    let world = World::new().await;
    world.wallet().await;
    world.bank(1);
    // Never read: no amount at all, and the other account is normal.
    let list = world.list(false).await;
    let bank = find(&list, BANK);
    assert!(bank.reading.is_none());
    assert!(!bank.payable);
    assert_eq!(bank.not_payable_reason, Some(code("WLT-1750")));
    assert!(find(&list, WALLET).payable);
    assert!(list.totals.is_empty(), "a total must not leave one out");

    balance(&world, "core-1", "XAF", 500);
    world.list(false).await;
    world.fakes.state().balances.remove("core-1");
    let later = |minutes: i64| {
        let millis = at(NOW).unix_millis() + minutes * 60_000;
        world
            .clock
            .set(kit_ids::Instant::from_unix_millis(millis).unwrap());
    };
    later(12);
    let list = world.list(false).await;
    let bank = find(&list, BANK);
    let reading = bank.reading.as_ref().unwrap();
    assert!(reading.stale);
    assert_eq!(reading.available, Some(money("XAF", 500)));
    assert_eq!(reading.as_of, Some(at(NOW)));
    assert!(
        bank.payable,
        "twelve minutes are within the limit of fifteen"
    );
    assert_eq!(list.as_of, at(NOW), "a total is as old as its oldest part");

    later(20);
    let list = world.list(false).await;
    let bank = find(&list, BANK);
    assert!(!bank.payable);
    assert_eq!(bank.not_payable_reason, Some(code("WLT-1751")));
    // Staff and others are told once, however often it is read.
    world.list(false).await;
    assert_eq!(world.events("balanceStale"), 1);
}

// Verifies: ACC-002, ACC-007.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_or_older_answer_of_a_source_is_not_taken() {
    let world = World::new().await;
    world.wallet().await;
    let hold = |currency: &str, minor: i64| Hold {
        amount: money(currency, minor),
        reason: code("authorisation"),
        ends_at: Some(at(NOW)),
    };
    let mut held = reading("XAF", 9000, 10_000);
    held.holds = vec![hold("XAF", 1000)];
    world.fakes.state().balances.insert(WALLET.to_owned(), held);
    let one = world.get(WALLET).await.unwrap();
    let read = one.account.reading.unwrap();
    assert_eq!(read.available, Some(money("XAF", 9000)));
    assert_eq!(read.booked, Some(money("XAF", 10_000)));
    assert_eq!(one.holds.len(), 1);
    assert_eq!(one.holds[0].amount, money("XAF", 1000));
    // Read again at once: the holds are still there, they come from no cache.
    assert_eq!(world.get(WALLET).await.unwrap().holds.len(), 1);
    // Another currency, a hold of another currency or below zero: no answer.
    for wrong in [
        reading("USD", 1, 1),
        Reading {
            holds: vec![hold("USD", 1)],
            ..reading("XAF", 1, 1)
        },
        Reading {
            holds: vec![hold("XAF", -1)],
            ..reading("XAF", 1, 1)
        },
    ] {
        world
            .fakes
            .state()
            .balances
            .insert(WALLET.to_owned(), wrong);
        let read = world.get(WALLET).await.unwrap().account.reading.unwrap();
        assert!(read.stale);
        assert_eq!(read.available, Some(money("XAF", 9000)));
    }
    // An older answer does not replace the stored one; one of the future is of now.
    let mut old = reading("XAF", 1, 1);
    old.as_of = at("2026-11-01T00:00:00.000Z");
    world.fakes.state().balances.insert(WALLET.to_owned(), old);
    world.get(WALLET).await.unwrap();
    let stored = "SELECT available FROM accounts.link";
    assert_eq!(world.db.ask(stored), "9000");
    let mut ahead = reading("XAF", 2, 2);
    ahead.as_of = at("2027-11-01T00:00:00.000Z");
    world
        .fakes
        .state()
        .balances
        .insert(WALLET.to_owned(), ahead);
    let read = world.get(WALLET).await.unwrap().account.reading.unwrap();
    assert_eq!(read.as_of, Some(at(NOW)));
}

// Verifies: ACC-009.
#[tokio::test(flavor = "multi_thread")]
async fn an_estimate_is_given_only_with_a_fresh_rate() {
    let world = World::new().await;
    world.wallet().await;
    world
        .linked(PERSON, DOLLARS, AccountKind::Wallet, "USD")
        .await;
    balance(&world, DOLLARS, "USD", 100);
    assert_eq!(world.list(false).await.estimate, None, "no rate");
    let currency = |code: &str| kit_money::Currency::parse(code).unwrap();
    let rate = Rate::parse(
        currency("USD"),
        currency("XAF"),
        "600",
        at("2027-01-01T00:00:00.000Z"),
    )
    .unwrap();
    world.fakes.state().rate = Some((rate, at(NOW)));
    let estimate = world.list(false).await.estimate.unwrap();
    assert_eq!(estimate.as_of, at(NOW));
    assert_eq!(estimate.rates.len(), 1);
    assert!(estimate.total.minor_units() > 9900);
    let old = kit_ids::Instant::from_unix_millis(
        at(NOW).unix_millis() - i64::try_from(Duration::from_secs(90_000).as_millis()).unwrap(),
    );
    world.fakes.state().rate = Some((rate, old.unwrap()));
    assert_eq!(world.list(false).await.estimate, None, "an old rate");
}

// Verifies: ACC-002, ACC-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_mark_that_was_changed_is_refused() {
    let world = World::new().await;
    world.wallet().await;
    world
        .linked(PERSON, SECOND_WALLET, AccountKind::Wallet, "XAF")
        .await;
    let page = |token: Option<kit_contract::Token>| ListRequest {
        include_hidden: false,
        page_size: Some(1),
        page_token: token,
    };
    let admitted = ask::<op::List>(Caller::Customer);
    let mut context = world.context();
    let first = world.module.list(&mut context, &admitted, page(None)).await;
    let mark = first.unwrap().next_page_token.unwrap();
    let changed = mark.as_str().replacen('1', "0", 1);
    let changed = page(Some(kit_contract::Token::parse(&changed).unwrap()));
    let refused = world.module.list(&mut context, &admitted, changed).await;
    assert_eq!(refusal(refused.unwrap_err()), "WLT-0002");
    let other = stranger::<op::List>();
    let refused = world
        .module
        .list(&mut context, &other, page(Some(mark)))
        .await;
    assert_eq!(refusal(refused.unwrap_err()), "WLT-0002");
}
