// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What payments in another currency cost.

use kit_ids::Instant;
use kit_money::{Currency, Rate};
use serde_json::{Value, json};

use crate::world::{NOW, Who, World, amount};

/// A payment of `minor` cents for which the card pays `billing`, with `fee` in it.
async fn cleared(world: &World, reference: &str, minor: i64, billing: i64, fee: i64) {
    let request = json!({
        "clearingRef": reference, "cardRef": "ref-1", "amount": amount("USD", minor),
        "billingAmount": amount("XAF", billing), "fee": amount("XAF", fee),
        "lastOfAuthorisation": true,
    });
    world.processor("HandleClearing", request).await.unwrap();
}

fn mid(value: &str, ends: i64) -> Vec<Rate> {
    let currency = |code| Currency::parse(code).unwrap();
    let ends = Instant::from_unix_millis(ends).unwrap();
    vec![Rate::parse(currency("USD"), currency("XAF"), value, ends).unwrap()]
}

fn period() -> Value {
    json!({ "from": "2026-12-01T00:00:00.000Z", "until": "2026-12-04T00:00:00.000Z" })
}

async fn listed(world: &World) -> Value {
    world.me("ListForeignPayments", period()).await.unwrap()
}

// Verifies: CRD-066.
#[tokio::test(flavor = "multi_thread")]
async fn both_amounts_rate_fee_and_margin_are_shown_and_the_margin_only_where_it_is_known() {
    let world = World::seeded().await;
    cleared(&world, "f1", 1_000, 6_300, 100).await;
    // Nobody answers, and then a rate that has ended: nothing is guessed.
    world.run_due().await;
    world.outside.get().rates = Some(mid("600", NOW - 1));
    world.run_due().await;
    let waiting = listed(&world).await;
    assert_eq!(waiting["payments"][0].get("margin"), None);
    assert_eq!(waiting["costs"][0]["unknown"], 1);
    world.outside.get().rates = Some(mid("600", NOW + 60_000));
    world.run_due().await;
    // What was compared stays, whatever the rate is later.
    world.outside.get().rates = Some(mid("610", NOW + 60_000));
    cleared(&world, "f2", 100, 600, 0).await;
    world.run_due().await;
    let list = listed(&world).await;
    let first = &list["payments"][1];
    assert_eq!(first["amount"], amount("USD", 1_000));
    assert_eq!(first["billingAmount"], amount("XAF", 6_300));
    assert_eq!(
        (&first["rate"], &first["referenceRate"]),
        (&json!("620"), &json!("600"))
    );
    assert_eq!(first["fee"], amount("XAF", 100));
    assert_eq!(first["margin"], amount("XAF", 200));
    // Cheaper than the mid rate is shown as it is.
    assert_eq!(list["payments"][0]["margin"], amount("XAF", -10));
    let cost = json!([{"billingAmount": amount("XAF", 6_900), "fee": amount("XAF", 100),
        "margin": amount("XAF", 190)}]);
    assert_eq!(list["costs"], cost);
    // Somebody else has none, and another period has none.
    let other = world.by(Who::Other, "ListForeignPayments", period()).await;
    assert_eq!(other.unwrap().get("payments"), None);
    let turned = json!({ "from": "2026-12-04T00:00:00.000Z", "until": "2026-12-01T00:00:00.000Z" });
    let turned = world.me("ListForeignPayments", turned).await;
    assert_eq!(turned.unwrap_err(), "WLT-0002");
    let early = json!({ "from": "2026-11-01T00:00:00.000Z", "until": "2026-12-01T00:00:00.000Z" });
    let early = world.me("ListForeignPayments", early).await.unwrap();
    assert_eq!((early.get("payments"), early.get("costs")), (None, None));
}

// Verifies: CRD-066.
#[tokio::test(flavor = "multi_thread")]
async fn a_margin_that_nobody_can_say_stays_unknown_and_what_was_paid_never_changes() {
    let world = World::seeded().await;
    cleared(&world, "f1", 1_000, 6_300, 100).await;
    world
        .clock
        .set(Instant::from_unix_millis(NOW + 48 * 3_600_000).unwrap());
    world.run_due().await;
    world.outside.get().rates = Some(mid("600", NOW + 99 * 3_600_000));
    world.run_due().await;
    let state = "SELECT reference FROM cards.foreign_payment";
    assert_eq!(world.ask(state), "unknown");
    // A fee that is the whole payment, or in another currency, cannot be read.
    for fee in [amount("XAF", 600), amount("USD", 1), amount("XAF", -1)] {
        let request = json!({
            "clearingRef": "f3", "cardRef": "ref-1", "amount": amount("USD", 100),
            "billingAmount": amount("XAF", 600), "fee": fee, "lastOfAuthorisation": true,
        });
        let refused = world.processor("HandleClearing", request).await;
        assert_eq!(refused.unwrap_err(), "WLT-0002");
    }
    assert_eq!(world.ask("SELECT count(*) FROM cards.clearing"), "1");
}
