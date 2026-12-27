// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exchange between two wallets of one person: the quoted rate is what is booked, each
//! currency for itself, and changing forth and back never wins money.

use std::sync::Arc;

use kit_contract::EntityRef;
use kit_db::Cause;
use kit_ids::Clock;
use kit_ids::{Instant, WalletId};
use kit_money::{Currency, Money, Ppm};
use movement::{
    ExchangeRules, Fault, MovementAmountMode, MovementEndpoint, MovementEndpointKind,
    MovementQuote, MovementState, QuoteRequest, op,
};
use pricing_limits as pricing;

use crate::sea::uuid;
use crate::world::{Person, World, code, etb, key, money};

pub(crate) fn usd() -> Currency {
    Currency::parse("USD").unwrap()
}

fn pcode(text: &str) -> pricing::Code {
    pricing::Code::parse(text).unwrap()
}

/// A margin of one per cent from the home currency.
pub(crate) fn terms() -> ExchangeRules {
    let set = pricing::MarginSet {
        code: pcode("margins"),
        version: 1,
        effective_from: Instant::from_unix_millis(0).unwrap(),
        rules: vec![pricing::MarginRule {
            code: pcode("home"),
            from: etb(),
            to: usd(),
            when: pricing::Condition::always(),
            margin: Ppm::new(10_000).unwrap(),
        }],
    };
    let allowed = [pricing::Allowed {
        movement_type: pcode("fx_conversion"),
        currency: etb(),
        received_currency: Some(usd()),
        channels: std::collections::BTreeSet::default(),
        roles: std::collections::BTreeSet::default(),
        levels: std::collections::BTreeSet::default(),
        amounts: (1, 1_000_000_000),
    }];
    ExchangeRules {
        margins: Arc::new(pricing::CheckedMargins::check(set, &allowed).unwrap()),
        rate_max_age_ms: 3_600_000,
    }
}

pub(crate) async fn rate(world: &World, value: &str) {
    let store = pricing::PricingLimits::new(world.clock.clone());
    let now = world.clock.now();
    let ends_at = Instant::from_unix_millis(now.unix_millis() + 86_400_000).unwrap();
    let new = pricing::NewRate {
        mid: pricing::MidRate::parse(usd(), etb(), value).unwrap(),
        source: "desk",
        read_at: now,
        ends_at,
        max_jump: Ppm::new(500_000).unwrap(),
        entered_by: None,
    };
    world
        .context()
        .transaction(Cause::operation("pricing.EnterRate"), async |tx| {
            store.add_rate(tx, &new).await
        })
        .await
        .unwrap();
}

async fn quote(
    world: &World,
    who: &Person,
    into: WalletId,
    units: i64,
) -> Result<MovementQuote, Fault> {
    let endpoint = |wallet: WalletId| MovementEndpoint {
        kind: MovementEndpointKind::Wallet,
        reference: Some(EntityRef::parse(&wallet.to_string()).unwrap()),
        account_id: None,
        account_code: None,
    };
    let request = QuoteRequest {
        movement_type: code("fx_conversion"),
        source: endpoint(who.wallet),
        destination: endpoint(into),
        amount_mode: MovementAmountMode::Send,
        amount: money(units),
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: None,
    };
    let of_key = key(world.next());
    let admitted = world.admitted::<op::Quote>(who, None, of_key).unwrap();
    let mut context = world.context();
    let quoted = world.engine.quote(&mut context, &admitted, request).await?;
    Ok(quoted.quote)
}

// Verifies: MOV-100, TRF-022. The quoted amounts and rate are booked, each currency balanced (I).
// for itself; a later rate changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_exchange_books_the_quoted_amounts_in_both_currencies() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let main = wallets::WalletPurpose::Main;
    let dollars = world.wallet_in(alice.party, main, usd()).await;
    assert!(quote(&world, &alice, dollars, 57_250).await.is_err());
    rate(&world, "57.25").await;
    let quoted = quote(&world, &alice, dollars, 57_250).await.unwrap();
    assert_eq!(quoted.received, Money::new(usd(), 989));
    // The rate is rounded down first, then the amount: 989, never 990.
    assert_eq!(quoted.total, money(57_250));
    let shown = quoted.content.as_ref().unwrap();
    assert_eq!(shown.act.as_str(), "payment_own");
    assert_eq!(shown.rows.len(), 8);
    // PRL-020: the rate, the margin in money and the amount received.
    assert_eq!(quoted.rate.unwrap().value_text(), "0.017292576419");
    let margin = &quoted.charges[0];
    assert_eq!(
        (margin.code.as_str(), margin.amount),
        ("margin", money(572))
    );
    rate(&world, "70").await;
    let of_key = key(world.next());
    let done = world.submit(&alice, &quoted, of_key, true).await.unwrap();
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(done.received, Money::new(usd(), 989));
    assert_eq!(world.available(alice.wallet).await, 1_000_000 - 57_250);
    assert_eq!(world.available(dollars).await, 989);
    let id = uuid(done.movement_id);
    let lines = world.number(&format!(
        "SELECT count(*) FROM ledger.line AS l JOIN ledger.journal AS j ON j.id = l.journal_id \
         WHERE j.movement_id = '{id}' AND (l.currency, l.side, l.amount) IN \
         (('ETB', 'debit', 57250), ('ETB', 'credit', 56678), ('ETB', 'credit', 572), \
          ('USD', 'debit', 989), ('USD', 'credit', 989))"
    ));
    assert_eq!(lines, 5);
}

// Verifies: TRF-022. Refused: the same currency, the wallet of another, an amount that gives (I).
// nothing, a rate that is too old.
#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_exchanged_is_refused() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let bob = world.person(0).await;
    let main = wallets::WalletPurpose::Main;
    let dollars = world.wallet_in(alice.party, main, usd()).await;
    let foreign = world.wallet_in(bob.party, main, usd()).await;
    let same = world
        .wallet(alice.party, wallets::WalletPurpose::Main)
        .await;
    rate(&world, "57.25").await;
    for (into, units) in [(same, 1_000), (foreign, 1_000), (dollars, 1), (dollars, 57)] {
        assert!(quote(&world, &alice, into, units).await.is_err(), "{units}");
    }
    assert!(quote(&world, &alice, dollars, 1_000).await.is_ok());
    world.at("2026-03-10T11:00:00.000Z");
    assert!(quote(&world, &alice, dollars, 1_000).await.is_err());
    assert_eq!(world.available(alice.wallet).await, 1_000_000);
}

// Verifies: PRL-020. Thousands of the smallest amounts changed forth and back never win.
#[test]
fn small_amounts_changed_forth_and_back_never_win() {
    let mid = pricing::MidRate::parse(usd(), etb(), "57.25").unwrap();
    let until = Instant::from_unix_millis(1).unwrap();
    let change = |amount: Money| {
        let amount = amount.require_positive().ok()?;
        let none = Ppm::new(0).unwrap();
        pricing::exchange(mid, none, amount, until).ok()
    };
    for units in 1..=5_000 {
        for start in [money(units), Money::new(usd(), units)] {
            let back = change(start).and_then(|there| change(there.received));
            if let Some(back) = back {
                assert!(back.received.minor_units() <= units, "{start:?}");
            }
        }
    }
}

// Verifies: MOV-016. The role can neither change what a quote gives nor complete an exchange (S).
// whose journal is not it.
#[tokio::test(flavor = "multi_thread")]
async fn no_sql_of_the_role_changes_what_an_exchange_gives() {
    let world = World::new().await;
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let by_hand = |change: &str| {
        let all = ["BEGIN", cause, "SET ROLE movement_write", change, "COMMIT"];
        world.db.psql("engine", &all).unwrap_err()
    };
    let refused = by_hand("UPDATE movement.exchange_quote SET received = 1");
    assert!(refused.contains("permission"), "{refused}");
    let put = "SELECT movement.put_exchange(gen_random_uuid(), 'USD', 1, 0, 'x', 0)";
    let refused = by_hand(put);
    assert!(refused.contains("no exchange"), "{refused}");
    // A stored exchange that nobody has booked is not completed by hand.
    let alice = world.person(10_000).await;
    let main = wallets::WalletPurpose::Main;
    let dollars = world.wallet_in(alice.party, main, usd()).await;
    rate(&world, "57.25").await;
    let quoted = quote(&world, &alice, dollars, 5_725).await.unwrap();
    world.engine.stop_at(1);
    let of_key = key(world.next());
    assert!(world.submit(&alice, &quoted, of_key, true).await.is_err());
    let step = |from: &str, to: &str| {
        format!(
            "SELECT movement.step(m.id, '{from}', '{to}', NULL, 1) FROM movement.movement AS m \
             WHERE m.movement_type = 'fx_conversion'"
        )
    };
    let (checking, authorised) = (step("received", "checking"), step("checking", "authorised"));
    let completed = step("authorised", "completed");
    let all = [
        "BEGIN",
        cause,
        "SET ROLE movement_write",
        &checking,
        &authorised,
    ];
    let mut all = all.to_vec();
    all.extend([completed.as_str(), "COMMIT"]);
    let refused = world.db.psql("engine", &all).unwrap_err();
    assert!(refused.contains("not the exchange"), "{refused}");
}

// Verifies: MOV-016, PRL-022. The database itself compares the quoted amounts with the stored (S).
// rate and its rounding: one unit more is refused, also in plain SQL of the role.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_amounts_that_are_not_those_of_the_stored_rate() {
    let world = World::new().await;
    rate(&world, "57.25").await;
    let now = world.clock.now().unix_millis();
    let put = |received: i64, margin: i64, shown: &str, ppm: i64| {
        let quote = format!(
            "SELECT movement.put_quote(ARRAY[q, q, gen_random_uuid(), gen_random_uuid()]::uuid[], \
             ARRAY['fx_conversion', 'pty_01jv000000e00800000000000p', 'd', 'app', \
             'pty_01jv000000e00800000000000p', 'ETB', 'approve', 'c'], \
             ARRAY[1, 57250, 57250, 57250, 0, 0, {now}, {now} + 60000]::bigint[], \
             '{{}}', '{{}}', '{{}}'), movement.put_exchange(q, 'USD', {received}, {margin}, \
             '{shown}', {ppm}) FROM (SELECT gen_random_uuid() AS q) AS made"
        );
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
            decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
        let all = [
            "BEGIN",
            cause,
            "SET ROLE movement_write",
            &quote,
            "ROLLBACK",
        ];
        world.db.psql("engine", &all)
    };
    let shown = "1 ETB = 0.017292576419 USD";
    put(989, 572, shown, 10_000).unwrap();
    for (received, margin, text, ppm) in [
        (990, 572, shown, 10_000),
        (989, 573, shown, 10_000),
        (989, 572, "1 ETB = 0.018 USD", 10_000),
        // Above the mid rate there is nothing: no margin below nought.
        (999, 0, "1 ETB = 0.017467248908 USD", -1),
    ] {
        let refused = put(received, margin, text, ppm).unwrap_err();
        assert!(refused.contains("not the amounts"), "{refused}");
    }
}

// Verifies: MOV-016. The database counts the smallest units of each currency as the money (I).
// library does.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_knows_the_decimals_of_every_currency() {
    let world = World::new().await;
    let letters = || 'A'..='Z';
    let known: Vec<String> = letters()
        .flat_map(|a| letters().flat_map(move |b| letters().map(move |c| [a, b, c])))
        .filter_map(|code| {
            let code: String = code.iter().collect();
            let found = Currency::parse(&code).or_else(|_| Currency::parse_points(&code));
            found.ok().map(|c| format!("('{code}', {})", c.decimals()))
        })
        .collect();
    assert!(known.len() > 100);
    let differs = world.db.ask(&format!(
        "SELECT coalesce(string_agg(c, ' '), 'none') FROM (VALUES {}) AS v(c, d) \
         WHERE movement.decimals(c) <> d",
        known.join(",")
    ));
    assert_eq!(differs.trim(), "none");
}

// Verifies: MOV-012, MOV-100. The program ends at each step of an exchange: after the job both (F).
// journals stand once or not at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_an_exchange_books_it_once_or_not_at_all() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let main = wallets::WalletPurpose::Main;
    let dollars = world.wallet_in(alice.party, main, usd()).await;
    rate(&world, "57.25").await;
    let mut done = 0;
    for nth in 1..=12 {
        let quoted = quote(&world, &alice, dollars, 5_725).await.unwrap();
        world.engine.stop_at(nth);
        let of_key = key(world.next());
        let _ = world.submit(&alice, &quoted, of_key, true).await;
        world.engine.stop_at(0);
        world.work().await;
        let lines = world.number("SELECT count(*) FROM ledger.line WHERE currency = 'USD'");
        done = world.number("SELECT count(*) FROM movement.movement WHERE state = 'completed'");
        assert_eq!(lines, 2 * done, "{nth}");
        assert_eq!(world.available(dollars).await, 98 * done, "{nth}");
        assert_eq!(
            world.available(alice.wallet).await,
            1_000_000 - 5_725 * done
        );
    }
    assert!(done > 0);
    world.consistent();
}

// Verifies: PRL-021. A pair that is stopped is not quoted, and what was quoted before is not
// booked any more.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_pair_exchanges_nothing() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let main = wallets::WalletPurpose::Main;
    let dollars = world.wallet_in(alice.party, main, usd()).await;
    rate(&world, "57.25").await;
    let quoted = quote(&world, &alice, dollars, 5_725).await.unwrap();
    let store = pricing::PricingLimits::new(world.clock.clone());
    world
        .context()
        .transaction(Cause::operation("pricing.SuspendPair"), async |tx| {
            store.suspend_pair(tx, usd(), etb(), "desk").await
        })
        .await
        .unwrap();
    assert!(quote(&world, &alice, dollars, 5_725).await.is_err());
    let of_key = key(world.next());
    let refused = world.submit(&alice, &quoted, of_key, true).await.unwrap();
    assert_eq!(refused.state, MovementState::Refused);
    assert_eq!(world.available(alice.wallet).await, 1_000_000);
    assert_eq!(world.available(dollars).await, 0);
}
