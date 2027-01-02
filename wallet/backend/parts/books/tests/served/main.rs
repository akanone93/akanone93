// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The three modules over TLS as another program meets them, on a real database and with the
//! sign-in `engine`.
#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::similar_names,
    clippy::large_futures,
    clippy::format_collect,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::too_many_lines,
    reason = "a test of a whole program may stop"
)]

#[path = "../../../../kit/program/tests/all/authority.rs"]
mod authority;
#[path = "../../../service/tests/harness/configured.rs"]
mod configured;
mod harness;
#[path = "../../../people/tests/harness/watch.rs"]
mod watch;
mod world;

use kit_contract::{Code, Module, Value};
use kit_db::Cause;
use kit_ids::{Instant, PartyId, WalletId};
use pricing_limits::{Cell as _, PricingEvent, Surroundings as _};
use serde_json::json;
use settlement::{SettlementEvent, SettlementPayoutAccountChanged};
use wallets::WalletEvent;

use world::{KEY, OTHER_KEY, RACE_KEY, Running, THIRD_KEY, World, lists};

const LEDGER: (Module, &str) = (Module::Ledger, "wallet.v1.LedgerService");
const WALLETS: (Module, &str) = (Module::Wallets, "wallet.v1.WalletService");
const SETTLEMENT: (Module, &str) = (Module::Settlement, "wallet.v1.SettlementService");
const PRICING: (Module, &str) = (Module::PricingLimits, "wallet.v1.PricingService");

fn account(code: &str) -> Value {
    json!({"code": code, "currency": "ETB", "ownerRef": "lon_01m8qedc00e008000000000009"})
}

fn goal() -> Value {
    json!({
        "kind": "WALLET_KIND_POT", "purpose": "WALLET_PURPOSE_GOAL", "currency": "ETB",
        "ownerRef": "sav_01m8qedc00e008000000000009",
        "partyId": "pty_01m8qedc00e008000000000009",
        "ownerKind": "person", "level": "level1"
    })
}

// Verifies: ARC-004, ARC-105, LED-001.
async fn the_ledger_answers_the_modules_of_its_list_and_nobody_else(world: &World) {
    let open = account("2000");
    let first = world
        .ask(Module::Savings, LEDGER, "OpenAccount", Some(KEY), &open)
        .await;
    assert_eq!(first.0, 200, "{first:?}");
    let id = first.1["account"]["id"].as_str().unwrap().to_owned();
    // The same intention once more, and the same key for something else.
    let again = world
        .ask(Module::Savings, LEDGER, "OpenAccount", Some(KEY), &open)
        .await;
    assert_eq!((again.0, &again.1["account"]["id"]), (200, &json!(id)));
    let other = account("9999");
    let reused = world
        .ask(Module::Savings, LEDGER, "OpenAccount", Some(KEY), &other)
        .await;
    assert_eq!(
        (reused.0, world::code(&reused.1).as_str()),
        (409, "WLT-0007")
    );
    let unknown = world
        .ask(
            Module::Savings,
            LEDGER,
            "OpenAccount",
            Some(OTHER_KEY),
            &other,
        )
        .await;
    assert_eq!(world::code(&unknown.1), "WLT-1011");
    // Without a key nothing is changed.
    let keyless = world
        .ask(Module::Savings, LEDGER, "OpenAccount", None, &open)
        .await;
    assert_ne!(keyless.0, 200);
    // `merchants` reaches this program for its wallets, and still never the ledger.
    for stranger in [Module::Merchants, Module::Transfers, Module::Messages] {
        let refused = world
            .ask(stranger, LEDGER, "OpenAccount", Some(OTHER_KEY), &open)
            .await;
        assert!([0, 403].contains(&refused.0), "{stranger:?}: {refused:?}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.account"), "1");
    // Each answer and each refusal stands in the records of the ledger itself.
    let refused = "SELECT count(*) > 0 FROM ledger.kit_records WHERE kind = 'denied'";
    assert_eq!(world.db.ask(refused), "t");
}

// Verifies: ARC-105, LED-001.
async fn an_account_is_opened_once_by_many_and_after_a_restart(
    world: &World,
    running: Running,
) -> Running {
    let open = account("2010");
    let ask = || {
        world.ask(
            Module::Savings,
            LEDGER,
            "OpenAccount",
            Some(RACE_KEY),
            &open,
        )
    };
    let (one, two, three) = tokio::join!(ask(), ask(), ask());
    let done: Vec<_> = [one, two, three]
        .into_iter()
        .filter(|answer| answer.0 == 200)
        .collect();
    assert_ne!(done.len(), 0);
    let id = done[0].1["account"]["id"].clone();
    assert!(id.is_string());
    assert!(done.iter().all(|answer| answer.1["account"]["id"] == id));
    // The program stops hard; another one answers the repeat with the same account.
    drop(running);
    let running = world.serve().await;
    let again = ask().await;
    assert_eq!((again.0, &again.1["account"]["id"]), (200, &id));
    let held = "SELECT count(*) FROM ledger.account WHERE code = '2010'";
    assert_eq!(world.db.ask(held), "1");
    running
}

// Verifies: ARC-105, WAL-003.
async fn no_wallet_is_opened_on_the_word_of_a_program(world: &World) {
    let open = goal();
    // `savings` may call, but brings no approval of a person.
    let refused = world
        .ask(Module::Savings, WALLETS, "Open", Some(KEY), &open)
        .await;
    assert_eq!(world::code(&refused.1), "WLT-1055", "{refused:?}");
    let stranger = world
        .ask(Module::Messages, WALLETS, "Open", Some(OTHER_KEY), &open)
        .await;
    assert!([0, 403].contains(&stranger.0), "{stranger:?}");
    assert_eq!(world.db.ask("SELECT count(*) FROM wallet.wallet"), "0");
}

// Verifies: ARC-024, ARC-105, PRL-041.
#[tokio::test(flavor = "multi_thread")]
async fn prices_come_from_the_newest_signed_snapshot_or_not_at_all() {
    let world = World::new(false).await;
    let prices = world.prices();
    // Nothing is held yet: every answer is missing, none is empty.
    assert!(prices.documents().is_none() && prices.languages().is_none());
    assert!(prices.rate_rules().is_none());
    let party = "pty_01m8qedc00e008000000000009".parse().unwrap();
    assert!(prices.raise_delay(party).is_none() && prices.customer(party).is_none());

    world.follow("", &lists());
    let documents = prices.documents().unwrap();
    let allowed = prices.allowed(&documents).unwrap();
    let types: Vec<_> = allowed
        .iter()
        .map(|one| one.movement_type.as_str())
        .collect();
    assert_eq!(types, ["p2p_transfer"]);
    assert_eq!(prices.rate_rules(), Some((900_000, 50_000)));
    // The country asks for 24 h, the delivered value is 4 h.
    assert_eq!(prices.raise_delay(party), Some(24 * 3_600_000));
    // What the institution chooses counts, as long as it is stricter than the country.
    let own = r#""pricing.limitRaiseDelay":"48 h","pricing.rateMaxJump":"3%""#;
    world.follow(own, &lists());
    assert_eq!(prices.raise_delay(party), Some(48 * 3_600_000));
    assert_eq!(prices.rate_rules(), Some((900_000, 30_000)));
    assert_eq!(prices.languages().unwrap(), ["en"]);
    // A customer without a known level is nobody.
    assert!(prices.customer(party).is_none());
    prices.learn(party, "pricing.GetRemainingLimits").await;
    assert!(prices.customer(party).is_some());
}

struct Fixed(&'static str);

impl kit_ids::Clock for Fixed {
    fn now(&self) -> kit_ids::Instant {
        kit_ids::Instant::parse(self.0).unwrap()
    }
}

// Verifies: ARC-024, ARC-105, CFG-100, STL-041.
#[tokio::test(flavor = "multi_thread")]
async fn the_days_and_shares_of_settlement_come_from_the_newest_release_or_not_at_all() {
    use settlement::{Outside as _, Sides as _};
    let world = World::new(false).await;
    let at = |now| world.clearing(std::sync::Arc::new(Fixed(now)));
    // Tuesday, the 4th of May 2027, 05:15 in the test country; in the world it is still Monday.
    let tuesday = at("2027-05-03T22:30:00.000Z");
    assert!(tuesday.shares().await.is_none() && tuesday.business_day().await.is_none());
    assert!(tuesday.business_day_end("ETB", 1).await.is_none());

    let calendar = r#"{"weekend":[7],"holidays":[{"date":"2027-05-03","name":{"en":"Day"}}]}"#;
    let mut documents = lists().to_vec();
    documents.push(("calendar", "main", calendar));
    world.follow("", &documents);
    let shares = tuesday.shares().await.unwrap();
    assert_eq!((shares.first, shares.second), (700_000, 900_000));
    assert_eq!(tuesday.business_day().await.unwrap(), "2027-05-04");
    // Before it lie the holiday and the Sunday of the institution, then Saturday and Friday, on
    // which the country rests: Thursday and Wednesday ended at midnight there.
    for (days, end) in [
        (1, "2027-04-29T17:15:00.000Z"),
        (2, "2027-04-28T17:15:00.000Z"),
    ] {
        let found = tuesday.business_day_end("ETB", days).await.unwrap();
        assert_eq!(found.to_string(), end, "{days}");
    }
    assert!(tuesday.business_day_end("ETB", u32::MAX).await.is_none());
    // On the holiday itself nothing is proposed.
    assert!(
        at("2027-05-03T09:00:00.000Z")
            .business_day()
            .await
            .is_none()
    );
}

// Verifies: ARC-105, STL-002, STL-028.
#[tokio::test(flavor = "multi_thread")]
async fn the_terms_and_times_of_settlement_come_from_the_newest_release_or_not_at_all() {
    use settlement::Outside as _;
    let world = World::new(false).await;
    // Tuesday, the 4th of May 2027, 05:15 in the test country.
    let tuesday = world.clearing(std::sync::Arc::new(Fixed("2027-05-03T22:30:00.000Z")));
    assert!(tuesday.terms("ETB").await.is_none());
    assert!(!tuesday.scheduled("daily_0200", 35).await);
    world.follow("", &lists());
    let terms = tuesday.terms("ETB").await.unwrap();
    assert_eq!(terms.business_date, "2027-05-04");
    assert!(terms.money_step > 0, "{terms:?}");
    let warnings = (
        terms.new_account_days,
        terms.average_factor,
        terms.average_of,
    );
    assert_eq!((warnings, terms.instant_per_day), ((30, 3, 10), 1));
    assert_eq!(terms.refund_share.parts(), 50_000);
    assert!(terms.arrival < terms.exception_due);
    // No limit of this country stands behind another currency.
    assert!(tuesday.terms("USD").await.is_none());
    let next = tuesday.next_payout("daily_0600").await.unwrap();
    assert_eq!(next.to_string(), "2027-05-03T23:15:00.000Z");
    assert!(tuesday.scheduled("monthly_end_0200", 35).await);
    assert!(!tuesday.scheduled("sometimes", 35).await);
}

// Verifies: ARC-105, STL-020.
#[tokio::test(flavor = "multi_thread")]
async fn reserve_and_debt_of_a_party_are_those_of_the_ledger() {
    use settlement::{Outside as _, Sides as _};
    let world = World::new(false).await;
    let clearing = world.clearing(std::sync::Arc::new(kit_ids::SystemClock));
    let (shop, other) = (
        "pty_01jv000000e00800000000000a",
        "pty_01jv000000e00800000000000b",
    );
    let of = async |party, currency| {
        let found = clearing.balances(party, currency).await.ok()?;
        Some((found.reserve, found.debt))
    };
    assert_eq!(of(shop, "ETB").await, Some((0, 0)));
    world.book(shop, "1320", "2220", 700).await;
    assert_eq!(of(shop, "ETB").await, Some((700, 700)));
    world.book(shop, "1320", "2220", 50).await;
    assert_eq!(of(shop, "ETB").await, Some((750, 750)));
    assert_eq!(of(other, "ETB").await, Some((0, 0)));
    assert_eq!(of(shop, "USD").await, Some((0, 0)));
    assert_eq!(of(shop, "none").await, None);
    // Nobody has proven the backing yet, so nobody says how much is free.
    assert!(clearing.own_money("ETB").await.is_err());
}

// Verifies: ARC-004, ARC-105.
async fn limits_are_told_to_the_modules_of_the_list(world: &World) {
    let party = json!({
        "partyId": "pty_01m8qedc00e008000000000009", "movementType": "p2p_transfer"
    });
    let ask = |from| world.ask(from, PRICING, "GetRemainingLimits", None, &party);
    // Before the snapshot is held nobody knows the limits.
    let early = ask(Module::Movement).await;
    assert_ne!(early.0, 200);
    world.follow("", &lists());
    let refused = ask(Module::Lending).await;
    assert!([0, 403].contains(&refused.0), "{refused:?}");
}

// Verifies: ARC-105, TRS-084.
async fn a_stop_order_holds_every_module(world: &World) {
    watch::stop(&world.db, 1, "part:engine", "lost");
    tokio::time::sleep(std::time::Duration::from_millis(2_500)).await;
    let asks = [
        (LEDGER, "OpenAccount", account("2020")),
        (WALLETS, "Open", goal()),
    ];
    for (to, operation, body) in asks {
        let held = world
            .ask(Module::Savings, to, operation, Some(THIRD_KEY), &body)
            .await;
        // Both calls reached their module a moment ago; now the door itself is shut.
        assert_eq!(held.0, 403, "{operation}: {held:?}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.account"), "2");
}

// Verifies: ARC-087, ARC-105, STL-035.
async fn batches_are_told_and_no_account_ends_without_the_owner(world: &World) {
    let merchant = "mer_01m8qedc00e008000000000001";
    let list = json!({"counterparty": merchant});
    let ask = |from, operation, key, body| world.ask(from, SETTLEMENT, operation, key, body);
    let none = ask(Module::Merchants, "ListBatches", None, &list).await;
    assert_eq!(none.0, 200, "{none:?}");
    assert!(none.1["batches"].as_array().is_none_or(Vec::is_empty));
    let batch = json!({"batchId": "stb_01m8qedc00e008000000000001"});
    let unknown = ask(Module::Merchants, "GetBatch", None, &batch).await;
    assert_eq!(world::code(&unknown.1), "WLT-0004", "{unknown:?}");
    // The word of `merchants` ends no account: the pass of the owner is missing.
    let end = json!({"counterparty": merchant, "destinationId": "dst-1"});
    let ended = ask(Module::Merchants, "EndPayoutAccount", Some(KEY), &end).await;
    assert!([401, 403].contains(&ended.0), "{ended:?}");
    let stranger = ask(Module::Savings, "ListBatches", None, &list).await;
    assert!([0, 403].contains(&stranger.0), "{stranger:?}");
}

// Verifies: ARC-106, MSG-001.
async fn what_happens_to_wallets_limits_and_batches_goes_to_messages(world: &World) {
    let party = PartyId::parse("pty_01m8qedc00e008000000000009").unwrap();
    let wallet = WalletId::parse("wal_01m8qedc00e008000000000009").unwrap();
    let code = |text: &str| Code::parse(text).unwrap();
    let closed = WalletEvent::Closed(wallets::WalletClosed {
        wallet_id: wallet,
        party_id: Some(party),
        reason_code: code("by_owner"),
    });
    let limit = PricingEvent::OwnLimitChanged(pricing_limits::PricingOwnLimitChanged {
        party_id: party,
        group: code("transfers"),
        start_time: Instant::parse("2027-01-01T00:00:00.000Z").unwrap(),
    });
    let account = SettlementEvent::PayoutAccountChanged(SettlementPayoutAccountChanged {
        counterparty: code("mer_01m8qedc00e008000000000001"),
        party_id: party,
        destination_id: code("dst-1"),
        state: settlement::SettlementDestinationState::Ended,
        usable_from: None,
    });
    // Written as the program writes them: with its own sign-in.
    let mut context = world.db.context("engine", "stf_1");
    let written = context.transaction(Cause::operation("wallet.Close"), async |tx| {
        kit_events::write(tx, wallet, &closed).await?;
        kit_events::write(tx, party, &limit).await?;
        kit_events::write(tx, party, &account).await?;
        Ok::<_, kit_db::DbError>(())
    });
    written.await.unwrap();
    // Nobody listens, so each is tried and kept: none is lost, and none counts as delivered.
    for schema in ["wallet", "pricing", "settlement"] {
        let question = format!(
            "SELECT string_agg(concat_ws(' ', subscriber, attempts > 0, passed, wanted), ';')
             FROM {schema}.kit_deliveries"
        );
        let mut state = String::new();
        for _ in 0..100 {
            state = world.db.ask(&question);
            if state.contains(" t ") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert_eq!(state, "messages t 0 1", "{schema}");
    }
}

// The watch signs in under one name for the whole server, so one test has it.
#[tokio::test(flavor = "multi_thread")]
async fn the_modules_of_the_engine_answer_over_the_network() {
    let world = World::new(true).await;
    let running = world.serve().await;
    the_ledger_answers_the_modules_of_its_list_and_nobody_else(&world).await;
    let _running = an_account_is_opened_once_by_many_and_after_a_restart(&world, running).await;
    no_wallet_is_opened_on_the_word_of_a_program(&world).await;
    limits_are_told_to_the_modules_of_the_list(&world).await;
    batches_are_told_and_no_account_ends_without_the_owner(&world).await;
    what_happens_to_wallets_limits_and_batches_goes_to_messages(&world).await;
    a_stop_order_holds_every_module(&world).await;
}
