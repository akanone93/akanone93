// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Limits and fee ceilings as a part takes them: typed, or refused.

use std::sync::Arc;
use std::time::Duration;

use configuration::values::{Level, Pack};
use configuration::{Ceiling, Reader, Unreleased, Wanted};
use kit_money::{Currency, Money};

use crate::release::{PAST, approve, put};
use crate::staff::trust_with;
use crate::{CAUSE, Rules, World, clock, serving};

/// A pack of an invented country with what money needs.
fn pack(country: &str) -> Pack {
    let entry = |key: &str, unit: &str, direction: &str, value: &str| {
        format!(
            r#"{{"key":"{key}","unit":"{unit}","evidence":"defined","source":{{"title":"t","section":"s"}},"readOn":"2026-12-01","direction":"{direction}","value":{value}}}"#
        )
    };
    let entries = [
        entry("money.currencies", "list", "fixed", r#"["ETB","USD"]"#),
        entry("money.decimals", "list", "fixed", r#"{"ETB":2,"USD":3}"#),
        entry("levels.used", "list", "fixed", r#"["level1"]"#),
        entry("limits.level1.dayMax", "minor:ETB", "max", r#""50000""#),
        entry("limits.level1.monthMax", "count", "max", r#""9""#),
        entry("limits.cashInDayMax", "minor:USD", "max", r#""100""#),
        entry(
            "fees.max",
            "minor:ETB",
            "max",
            r#"{"p2p_transfer":"0","bank_transfer_out":{"upTo":"100","fee":"5","above":"9"},"instant_out":"-1"}"#,
        ),
    ];
    let text = format!(
        r#"{{"country":"{country}","packVersion":"t.1","groups":{{"all":[{}]}}}}"#,
        entries.join(",")
    );
    Pack::read(text.as_bytes()).unwrap()
}

async fn reader(world: &mut World, country: &str) -> Reader {
    Reader::start(
        &mut world.ctx,
        pack(country),
        Arc::new(Rules("")),
        clock(),
        trust_with("test", Duration::ZERO),
    )
    .await
    .unwrap()
}

const SHOP: &str = r#"{"code":"shop","names":{"en":"S"},"currency":"ETB","levels":["level1"],"values":{"limits.level1.dayMax":30000}}"#;
const INSTITUTION_ROW: &str = "INSERT INTO config.institution (id, code, legal_name, country, \
    organisation_ref) VALUES (uuidv7(), 'abc', 'A', 'XU', 'org')";

/// The first release and two products, one that states its currency and one that does not.
async fn with_products() -> World {
    let (mut world, _, module) = serving().await;
    let plain = r#"{"code":"plain","names":{"en":"P"}}"#;
    for (name, content) in [("shop", SHOP), ("plain", plain)] {
        let title = format!("r-{name}");
        put(&mut world, &module, &title, "products", name, content).await;
        approve(&world, &title);
        world
            .run(false, &format!("UPDATE config.release SET state = 'scheduled', effective_at = '{PAST}' WHERE title = '{title}'"))
            .unwrap();
        assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 1);
    }
    world
}

fn institution(world: &World) {
    world
        .db
        .psql("postgres", &["BEGIN", CAUSE, INSTITUTION_ROW, "COMMIT"])
        .unwrap();
}

fn ask<'a>(key: &'a str, product: Option<&'a str>, currency: &str) -> Wanted<'a> {
    Wanted {
        key,
        product,
        currency: Currency::parse(currency).unwrap(),
    }
}

// Verifies: CFG-020, CFG-021, CFG-022, CFG-047.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_takes_amounts_with_their_currency_and_level() {
    let mut world = with_products().await;
    let day = ask("limits.level1.dayMax", None, "ETB");
    let without = reader(&mut world, "XU").await;
    assert_eq!(
        without.limit(day),
        Err(Unreleased::Missing),
        "no institution"
    );
    institution(&world);
    let part = reader(&mut world, "XU").await;
    let etb = day.currency;
    let found = part.limit(day).unwrap();
    assert_eq!(found.amount, Money::new(etb, 40_000));
    assert_eq!(
        (found.exponent, found.origin, found.snapshot),
        (2, Level::Institution, 3)
    );
    let shop = part.limit(ask("limits.level1.dayMax", Some("shop"), "ETB"));
    let shop = shop.unwrap();
    assert_eq!(
        (shop.amount, shop.origin),
        (Money::new(etb, 30_000), Level::Product)
    );
    let money = |n| Money::new(etb, n);
    assert_eq!(
        part.fee_ceiling("p2p_transfer", etb),
        Ok(Ceiling::Flat(money(0)))
    );
    let stepped = Ceiling::Stepped {
        up_to: money(100),
        fee: money(5),
        above: money(9),
    };
    assert_eq!(part.fee_ceiling("bank_transfer_out", etb), Ok(stepped));
}

// Verifies: CFG-022, CFG-047, CFG-066.
#[tokio::test(flavor = "multi_thread")]
async fn a_value_that_is_not_certain_is_refused() {
    let mut world = with_products().await;
    institution(&world);
    let part = reader(&mut world, "XU").await;
    let level1 = "limits.level1.dayMax";
    let refused = [
        (ask(level1, None, "USD"), Unreleased::Currency),
        (ask(level1, Some("plain"), "ETB"), Unreleased::Missing),
        (ask(level1, Some("none"), "ETB"), Unreleased::Missing),
        (ask(level1, Some("shop"), "USD"), Unreleased::Currency),
        (
            ask("limits.level2.dayMax", None, "ETB"),
            Unreleased::Missing,
        ),
        (
            ask("limits.level1.paymentMax", None, "ETB"),
            Unreleased::Missing,
        ),
        (
            ask("limits.level1.monthMax", None, "ETB"),
            Unreleased::Currency,
        ),
        // The pack counts other minor units than the currency has.
        (
            ask("limits.cashInDayMax", None, "USD"),
            Unreleased::Contradiction,
        ),
        (ask("money.decimals", None, "ETB"), Unreleased::Unknown),
        (ask("limits.nothing", None, "ETB"), Unreleased::Unknown),
    ];
    for (wanted, why) in refused {
        assert_eq!(part.limit(wanted), Err(why), "{wanted:?}");
    }
    let etb = Currency::parse("ETB").unwrap();
    let usd = Currency::parse("USD").unwrap();
    for (movement, currency, why) in [
        ("instant_out", etb, Unreleased::Contradiction),
        ("cash_out", etb, Unreleased::Missing),
        ("p2p_transfer", usd, Unreleased::Currency),
    ] {
        assert_eq!(part.fee_ceiling(movement, currency), Err(why), "{movement}");
    }
    // The pack of another country says nothing about this institution.
    let other = reader(&mut world, "XB").await;
    let day = ask(level1, None, "ETB");
    assert_eq!(other.limit(day), Err(Unreleased::Country));
    assert_eq!(
        other.fee_ceiling("p2p_transfer", etb),
        Err(Unreleased::Country)
    );
    let trust = trust_with("test", Duration::ZERO);
    let empty = Reader::empty(pack("XU"), Arc::new(Rules("")), clock(), trust);
    assert_eq!(empty.limit(day), Err(Unreleased::NotReady));
}
