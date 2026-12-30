// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Controls and limits.

use serde_json::{Value, json};

use crate::world::{DAY, Who, World, amount, card, decision, payment};

/// Controls of card 1 with one field.
fn with(field: &str, value: Value) -> Value {
    let mut request = json!({ "cardId": card(1) });
    request[field] = value;
    request
}

fn limit(field: &str, minor: i64) -> Value {
    with(field, amount("XAF", minor))
}

/// A payment with card 1 of another kind, in another country or through another channel.
async fn paid(world: &World, reference: &str, field: &str, value: &str) -> String {
    let mut request = payment("ref-1", reference, 100);
    match field {
        "channel" => request["channel"] = json!(value),
        "kind" => request["kind"] = json!(value),
        other => request["merchant"][other] = json!(value),
    }
    decision(&world.processor("HandleAuthorisation", request).await)
}

// Verifies: CRD-031.
#[tokio::test(flavor = "multi_thread")]
async fn restricting_needs_a_session_and_widening_an_approval() {
    let world = World::seeded().await;
    let narrow = [
        with("online", json!(false)),
        with("regions", json!({ "codes": ["XA"] })),
        with("blockedMerchants", json!({ "refs": ["shop-9"] })),
        limit("limitDay", 5_000),
    ];
    let wide = [
        with("abroad", json!(true)),
        with("online", json!(true)),
        with("regions", json!({ "codes": ["XA", "XB"] })),
        with("regions", json!({ "codes": ["XB"] })),
        with("regions", json!({ "codes": [] })),
        with("blockedMerchants", json!({ "refs": [] })),
        with(
            "temporary",
            json!({ "entries": [
            { "control": "abroad", "endsAt": "2026-12-02T09:00:00.000Z" }] }),
        ),
    ];
    for request in narrow {
        let name = if request.get("limitDay").is_some() {
            "SetLimits"
        } else {
            "SetControls"
        };
        world.by(Who::Session, name, request).await.unwrap();
    }
    for request in wide {
        let answer = world.by(Who::Session, "SetControls", request.clone()).await;
        assert_eq!(answer.unwrap_err(), "WLT-0012", "{request}");
    }
    for request in [limit("limitDay", 6_000), json!({ "cardId": card(1) })] {
        let answer = world.by(Who::Session, "SetLimits", request).await;
        assert_eq!(answer.unwrap_err(), "WLT-0012");
    }
    let stored = world.me("Get", json!({ "cardId": card(1) })).await.unwrap();
    assert_eq!(stored["controls"]["limitDay"], amount("XAF", 5_000));
    assert!(stored["controls"]["abroad"].is_null() && stored["controls"]["online"].is_null());
}

// Verifies: CRD-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_holds_for_the_next_authorisation() {
    let world = World::seeded().await;
    let changes = [
        (
            with("contactless", json!(false)),
            ("channel", "CARD_CHANNEL_CONTACTLESS"),
            "contactless",
        ),
        (
            with("online", json!(false)),
            ("channel", "CARD_CHANNEL_ONLINE"),
            "online",
        ),
        (
            with("cashMachine", json!(false)),
            ("kind", "CARD_REQUEST_KIND_CASH"),
            "cash_machine",
        ),
        (
            with("blockedMerchants", json!({ "refs": ["shop-2"] })),
            ("merchantRef", "shop-2"),
            "merchant_blocked",
        ),
        (
            with("regions", json!({ "codes": ["XA"] })),
            ("country", "XB"),
            "abroad",
        ),
    ];
    for (n, (change, (field, value), reason)) in changes.into_iter().enumerate() {
        world.by(Who::Session, "SetControls", change).await.unwrap();
        let got = paid(&world, &format!("c{n}"), field, value).await;
        assert_eq!(got, reason);
    }
    world
        .me("SetControls", with("abroad", json!(true)))
        .await
        .unwrap();
    assert_eq!(paid(&world, "region", "country", "XB").await, "region");
    assert_eq!(world.events("paymentRefused"), "6");
}

/// Card 1 as a card of the bank, about which the processor decides.
fn debit(world: &World) {
    world.by_the_owner(&format!(
        "UPDATE cards.card SET kind = 'debit' WHERE id = '{}';",
        card(1)
    ));
}

// Verifies: CRD-030.
// Verifies: CRD-032.
// Example: CRD-032/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_unconfirmed_widening_is_not_made_and_a_restriction_is_kept_and_retried() {
    let world = World::seeded().await;
    debit(&world);
    world.outside.get().down = true;
    let widened = world.me("SetControls", with("abroad", json!(true))).await;
    assert_eq!(widened.unwrap_err(), "WLT-1908");
    let narrowed = world.by(Who::Session, "SetControls", with("online", json!(false)));
    narrowed.await.unwrap();
    let stored = world.me("Get", json!({ "cardId": card(1) })).await.unwrap();
    assert!(stored["controls"]["abroad"].is_null() && stored["controls"]["online"].is_null());
    assert_eq!(world.outside.get().controls.len(), 0);
    world.outside.get().down = false;
    world.run_due().await;
    let told = world.outside.get().controls.last().cloned().unwrap();
    assert_eq!(told.switches, [false, false, true, true, false]);
    world
        .me("SetControls", with("abroad", json!(true)))
        .await
        .unwrap();
    let told = world.outside.get().controls.last().cloned().unwrap();
    assert_eq!(told.switches, [false, true, true, true, false]);
}

// Verifies: CRD-033.
#[tokio::test(flavor = "multi_thread")]
async fn a_limit_above_the_largest_is_refused_and_each_limit_holds() {
    let world = World::seeded().await;
    let above = world.me("SetLimits", limit("limitPayment", 100_001)).await;
    assert_eq!(above.unwrap_err(), "WLT-1910");
    let limits = [
        ("limitPayment", 99, "limit_payment"),
        ("limitDay", 99, "limit_day"),
        ("limitMonth", 99, "limit_month"),
    ];
    for (n, (field, minor, reason)) in limits.into_iter().enumerate() {
        world.me("SetLimits", limit(field, minor)).await.unwrap();
        assert_eq!(world.decided("ref-1", &format!("l{n}"), 100).await, reason);
        assert_eq!(world.decided("ref-1", &format!("u{n}"), 0).await, "system");
    }
}

// Verifies: CRD-033.
// Verifies: CRD-040.
#[tokio::test(flavor = "multi_thread")]
async fn a_limit_is_not_passed_by_many_at_once_or_by_the_module_itself() {
    let world = World::seeded().await;
    world.me("SetLimits", limit("limitDay", 250)).await.unwrap();
    let all = tokio::join!(
        world.decided("ref-1", "m1", 100),
        world.decided("ref-1", "m2", 100),
        world.decided("ref-1", "m3", 100),
        world.decided("ref-1", "m4", 100),
        world.decided("ref-1", "m5", 100),
    );
    let all = [all.0, all.1, all.2, all.3, all.4];
    let approved = all.iter().filter(|a| *a == "approve").count();
    assert_eq!(approved, 2, "{all:?}");
    assert_eq!(world.outside.get().holds.len(), 2);
    let month = "INSERT INTO cards.authorisation (id, card_id, connector, processor_ref, \
        request_hash, channel, category, country, amount_minor, amount_currency, billing_minor, \
        currency, reversed_minor, state, single_use, day, month, deadline_ms, decided_ms, \
        void_unsent, told) VALUES (gen_random_uuid(), '{card}', 'sample', 'by-hand', \
        sha256('x'), 'chip', 'grocery', 'XA', 100, 'XAF', 100, 'XAF', 0, 'deciding', false, \
        '2026-12-01', '2026-12', 4000000000000, 0, false, false)";
    let refused = world.as_module(&month.replace("{card}", &card(1)));
    assert!(refused.unwrap_err().contains("WC003"));
}

// Verifies: CRD-034.
// Example: CRD-034/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_delayed_category_is_switched_on_only_after_the_delay() {
    let world = World::seeded().await;
    let open = with("blockedCategories", json!({ "codes": [] }));
    let waiting = world.me("SetControls", open.clone()).await.unwrap();
    assert_eq!(
        waiting["controls"]["categoryUnlock"][0]["unlockAt"],
        "2026-12-02T09:15:04.120Z"
    );
    let again = world.me("SetControls", open.clone()).await;
    assert_eq!(again.unwrap_err(), "WLT-1911");
    world.after(core::time::Duration::from_hours(2));
    assert_eq!(paid(&world, "g1", "category", "gambling").await, "category");
    world.after(DAY);
    assert_eq!(paid(&world, "g2", "category", "gambling").await, "approve");
}

// Verifies: CRD-034.
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_switch_on_is_cancelled_at_once() {
    let world = World::seeded().await;
    let open = with("blockedCategories", json!({ "codes": [] }));
    world.me("SetControls", open).await.unwrap();
    let cancel = with("blockedCategories", json!({ "codes": ["gambling"] }));
    let done = world.by(Who::Session, "SetControls", cancel).await.unwrap();
    assert_eq!(
        done["controls"]["categoryUnlock"]
            .as_array()
            .map_or(0, Vec::len),
        0
    );
    world.after(DAY * 2);
    assert_eq!(paid(&world, "g1", "category", "gambling").await, "category");
}

// Verifies: CRD-035.
#[tokio::test(flavor = "multi_thread")]
async fn a_temporary_permission_ends_by_itself_and_is_never_too_long() {
    let world = World::seeded().await;
    let until = |control: &str, end: &str| {
        with(
            "temporary",
            json!({ "entries": [{ "control": control, "endsAt": end }] }),
        )
    };
    for (control, end) in [
        ("abroad", "2027-01-01T00:00:00.000Z"),
        ("abroad", "2026-11-30T00:00:00.000Z"),
        ("everything", "2026-12-02T00:00:00.000Z"),
    ] {
        let answer = world.me("SetControls", until(control, end)).await;
        assert_eq!(answer.unwrap_err(), "WLT-0002", "{control} {end}");
    }
    let day = until("abroad", "2026-12-02T09:00:00.000Z");
    world.me("SetControls", day).await.unwrap();
    assert_eq!(paid(&world, "t1", "country", "XB").await, "approve");
    world.after(DAY);
    assert_eq!(paid(&world, "t2", "country", "XB").await, "abroad");
}
