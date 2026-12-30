// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Parked attacks on the ends of a payment: a verdict beside the answer of the network, returns
//! that do not fit their original, refunds that fail or come in many small parts, and a merchant
//! that is described wrongly.

use std::sync::Arc;

use movement::{Class, Fault, MerchantAccount, Movement, MovementState, QuoteRequest};
use pricing_limits::GiveBack;

use crate::outside::rules_giving;
use crate::parked::{Foreign, settled};
use crate::receiving::{report_from, returned, sent_out};
use crate::sea::{BANK, Say, answer};
use crate::sending_faults::{report, resolve, settled as sent_settled};
use crate::shops::Bench;
use crate::world::{Person, World, key, money};

/// Sends and says that an equal payment shortly before was meant, as `MOV-005` asks.
async fn again(bench: &Bench, who: &Person, request: QuoteRequest) -> Result<Movement, Fault> {
    let quote = bench.quote(who, request).await?;
    let number = key(bench.world.next());
    bench.world.submit(who, &quote, number, true).await
}

// Verifies: MOV-024, MOV-025 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_verdict_of_the_staff_beside_the_answer_of_the_network_ends_a_payment_once() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let mut sent = Vec::new();
    for _ in 0..4 {
        sent.push(world.send_out(&alice, 10_000).await);
    }
    let sea = &world.outside.sea;
    for (nth, movement) in sent.iter().enumerate() {
        let request = movement::Request {
            movement: movement.movement_id,
            connector: BANK,
            request_key: sea.sent.lock().unwrap()[nth].1,
        };
        let paper = answer(Say::Is(Class::Done), request, 10_000).unwrap();
        // Four letters are base64 of three bytes, and a code as well.
        let name = format!("pap{nth}");
        sea.papers.lock().unwrap().insert(name, paper);
    }
    world.at("2026-03-10T09:16:00.000Z");
    let before = world.available(alice.wallet).await;
    for (nth, movement) in sent.iter().enumerate() {
        let (id, name) = (movement.movement_id, format!("pap{nth}"));
        let told = tokio::join!(
            resolve(&world, id, true, &name),
            report(&world, id, BANK, &name),
            resolve(&world, id, true, &name),
            report(&world, id, BANK, &name),
        );
        world.work().await;
        assert_eq!(world.state_of(movement), "completed", "{told:?}");
        assert!(!(told.0.is_ok() && told.2.is_ok()), "{told:?}");
        sent_settled(&world);
    }
    // What was held is what was paid; nothing came back and nothing went twice.
    assert_eq!(world.available(alice.wallet).await, before);
    assert_eq!(world.count("movement.verdict"), "4");
}

// Verifies: MOV-045 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_return_before_its_original_ended_or_in_another_currency_credits_nobody() {
    let (world, sender, engine, door, _, _) = Box::pin(sent_out()).await;
    // A second payment that the network has not confirmed.
    "ref2".clone_into(&mut world.outside.sea.reference.lock().unwrap());
    let open = world.send_out(&sender, 10_000).await;
    assert_ne!(world.state_of(&open), "completed");
    let left = world.available(sender.wallet).await;
    let early = returned("e1", 10_000, "ref2");
    let told = report_from(&world, &engine, BANK, &early).await;
    let state = told.map(|done| done.standing.state);
    assert!(!matches!(state, Ok(MovementState::Completed)), "{state:?}");
    let abroad = world.engine.clone().with_arrivals(Arc::new(Foreign(door)));
    let foreign = returned("e2", 5_000, "ref1");
    let told = report_from(&world, &abroad, BANK, &foreign).await;
    let state = told.map(|done| done.standing.state);
    assert!(!matches!(state, Ok(MovementState::Completed)), "{state:?}");
    let _ = engine.resume(&mut world.context(), i64::MAX / 2, 10).await;
    assert_eq!(world.available(sender.wallet).await, left);
    let given = "SELECT coalesce(sum(given), 0) FROM movement.given_back";
    assert_eq!(world.number(given), 0);
}

// Verifies: MOV-044 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_that_fails_or_is_never_confirmed_keeps_no_part() {
    let bench = Bench::refunding().await;
    let world = &bench.world;
    let payer = world.person(100_000).await;
    let (id, shop) = bench.merchant().await;
    let payment = Bench::payment(&payer, id, 10_000);
    let paid = again(&bench, &payer, payment).await.unwrap();
    let got = paid.received.minor_units();
    // Quotes that nobody confirms take nothing from what may be given back.
    for _ in 0..3 {
        let request = Bench::refund(&shop, paid.movement_id, got);
        bench.quote(&shop, request).await.unwrap();
    }
    // The merchant spends the money between the quote and the confirmation.
    let request = Bench::refund(&shop, paid.movement_id, got);
    let quote = bench.quote(&shop, request).await.unwrap();
    world.pay_out(shop.wallet, payer.wallet, got).await;
    let number = key(world.next());
    let refused = world.submit(&shop, &quote, number, false).await;
    let done = refused.map(|movement| movement.state);
    assert!(!matches!(done, Ok(MovementState::Completed)), "{done:?}");
    assert_eq!(world.available(shop.wallet).await, 0);
    // With money again, the whole may still be given back, and only once.
    world.fund(shop.wallet, 2 * got).await;
    let request = || Bench::refund(&shop, paid.movement_id, got);
    again(&bench, &shop, request()).await.unwrap();
    assert!(again(&bench, &shop, request()).await.is_err());
    assert_eq!(world.available(shop.wallet).await, got);
}

// Verifies: MOV-044 (E).
#[tokio::test(flavor = "multi_thread")]
async fn many_small_refunds_give_back_no_more_charges_than_were_taken() {
    let bench = Bench::refunding().await;
    let world = &bench.world;
    let [paying, _] = rules_giving(500, 100_000_000, None, GiveBack::Proportion);
    let mut rules = world.outside.rules.lock().unwrap().clone();
    rules.insert("merchant_payment", paying);
    *world.outside.rules.lock().unwrap() = rules;
    let payer = world.person(10_000).await;
    let (id, shop) = bench.merchant().await;
    let payment = Bench::payment(&payer, id, 10_000);
    let paid = again(&bench, &payer, payment).await.unwrap();
    let got = paid.received.minor_units();
    // Parts of one, of seven and of odd sizes, each rounded on its own, and the rest.
    let mut rest = got;
    for units in [1, 1, 1, 7, 7, 13, 101, 333, 999, 1_001, 2_503] {
        let refund = Bench::refund(&shop, paid.movement_id, units);
        again(&bench, &shop, refund).await.unwrap();
        rest -= units;
        assert!(world.available(payer.wallet).await <= 10_000);
        assert_eq!(world.available(shop.wallet).await, rest);
    }
    let last = Bench::refund(&shop, paid.movement_id, rest);
    again(&bench, &shop, last).await.unwrap();
    // Everything went back: neither a unit too much nor one that stays with nobody.
    assert_eq!(world.available(payer.wallet).await, 10_000);
    assert_eq!(world.available(shop.wallet).await, 0);
    settled(world);
}

// Verifies: MOV-004 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_merchant_that_is_described_wrongly_is_paid_nothing() {
    let bench = Bench::refunding().await;
    let world = &bench.world;
    let payer = world.person(100_000).await;
    let thief = world.person(0).await;
    let (id, shop) = bench.merchant().await;
    let right = bench.shop(id);
    let before = world.available(payer.wallet).await;
    // The private wallet of somebody else, of the owner under a wrong name, and an account for
    // unsettled money that was never opened.
    for (name, wrong) in [
        (
            "private wallet",
            movement::Merchant {
                wallet: thief.wallet,
                party: thief.party,
                ..right
            },
        ),
        (
            "another owner",
            movement::Merchant {
                party: thief.party,
                ..right
            },
        ),
        (
            "another wallet",
            movement::Merchant {
                wallet: thief.wallet,
                ..right
            },
        ),
        (
            "no account",
            movement::Merchant {
                account: MerchantAccount::Unsettled,
                ..right
            },
        ),
        (
            "not active",
            movement::Merchant {
                active: false,
                ..right
            },
        ),
    ] {
        bench.put_shop(wrong);
        let sent = again(&bench, &payer, Bench::payment(&payer, id, 5_000)).await;
        let done = sent.map(|movement| movement.state);
        assert!(
            !matches!(done, Ok(MovementState::Completed)),
            "{name}: {done:?}"
        );
        assert_eq!(world.available(payer.wallet).await, before, "{name}");
        assert_eq!(world.available(thief.wallet).await, 0, "{name}");
        assert_eq!(world.available(shop.wallet).await, 0, "{name}");
    }
    bench.put_shop(right);
    let sent = again(&bench, &payer, Bench::payment(&payer, id, 5_000)).await;
    assert_eq!(
        sent.unwrap().received,
        money(world.available(shop.wallet).await)
    );
}

/// The money of a merchant that is not settled yet.
async fn unsettled(world: &World, merchant: kit_ids::MerchantId) {
    let request = ledger::OpenAccountRequest {
        code: crate::world::code("2210"),
        currency: money(0).currency(),
        owner_ref: Some(kit_contract::EntityRef::parse(&merchant.to_string()).unwrap()),
        policy: None,
        overdraft_limit: None,
        busy: false,
    };
    let cause = kit_db::Cause::operation("merchants.Test");
    let mut context = world.context();
    let opened = context.transaction(cause, async |tx| {
        world.ledger.open_account(tx, &request).await
    });
    opened.await.unwrap();
}

// Verifies: MOV-044 (C).
#[tokio::test(flavor = "multi_thread")]
async fn refunds_that_drain_the_unsettled_money_together_take_none_twice() {
    for _ in 0..3 {
        let bench = Bench::refunding().await;
        let world = &bench.world;
        let payer = world.person(100_000).await;
        let (id, shop) = bench.merchant().await;
        let mut account = bench.shop(id);
        account.account = MerchantAccount::Unsettled;
        bench.put_shop(account);
        unsettled(world, id).await;
        let mut paid = Vec::new();
        for units in [10_000, 9_000, 8_000] {
            let payment = Bench::payment(&payer, id, units);
            paid.push(bench.send(&payer, payment).await.unwrap());
        }
        // Half of it was settled in the meantime: the rest does not reach for all refunds, and
        // the wallet of the merchant holds a little.
        world.fund(shop.wallet, 1_000).await;
        let had = world.available(payer.wallet).await;
        let refund = |nth: usize| {
            let got = paid[nth].received.minor_units();
            bench.send(&shop, Bench::refund(&shop, paid[nth].movement_id, got))
        };
        let done = tokio::join!(refund(0), refund(1), refund(2), refund(0), refund(1));
        let done = [done.0, done.1, done.2, done.3, done.4];
        let back: i64 = [0, 1, 2, 0, 1]
            .iter()
            .zip(&done)
            .filter(|(_, answer)| answer.is_ok())
            .map(|(nth, _)| paid[*nth].received.minor_units())
            .sum();
        let whole: i64 = paid.iter().map(|one| one.received.minor_units()).sum();
        assert!(back > 0 && back <= whole, "{back}: {done:?}");
        // The payer gets the charges of a refunded payment back as well.
        let gross: i64 = [10_000, 9_000, 8_000, 10_000, 9_000]
            .iter()
            .zip(&done)
            .filter(|(_, answer)| answer.is_ok())
            .map(|(units, _)| units)
            .sum();
        assert_eq!(world.available(payer.wallet).await, had + gross);
        let sums = "SELECT coalesce(sum(CASE WHEN l.side = 'credit' THEN l.amount \
            ELSE -l.amount END), 0) FROM ledger.line AS l \
            JOIN ledger.account AS a ON a.id = l.account_id WHERE a.code = '2210'";
        let left = world.number(sums);
        assert!(left >= 0, "{left}");
        let wallet = world.available(shop.wallet).await;
        assert_eq!(left + wallet, whole + 1_000 - back, "{done:?}");
        settled(world);
    }
}

// Verifies: MOV-020 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_payee_that_is_removed_after_the_approval_gets_nothing_and_the_money_comes_back() {
    let world = World::new().await;
    let sea = &world.outside.sea;
    let alice = world.person(100_000).await;
    let before = world.available(alice.wallet).await;
    sea.shut.store(true, std::sync::atomic::Ordering::SeqCst);
    let waits = world.send_out(&alice, 10_000).await;
    sea.payees.lock().unwrap().clear();
    sea.shut.store(false, std::sync::atomic::Ordering::SeqCst);
    for _ in 0..3 {
        world.work().await;
    }
    assert_eq!(sea.sent.lock().unwrap().len(), 0);
    assert!(world.available(alice.wallet).await <= before - 10_000);
    let ended = crate::cancel::cancel(&world, &alice, &waits).await;
    assert_eq!(ended.unwrap().state, movement::MovementState::Cancelled);
    assert_eq!(world.available(alice.wallet).await, before);
    world.work().await;
    assert_eq!(sea.sent.lock().unwrap().len(), 0);
    sent_settled(&world);
}
