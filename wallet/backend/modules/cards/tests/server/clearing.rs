// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Clearing, debts and stand-in.

use serde_json::{Value, json};

use crate::world::{Who, World, amount, card, decision, order, payment};

fn clearing(reference: &str, of: Option<&str>, minor: i64, last: bool) -> Value {
    let mut request = json!({
        "clearingRef": reference, "cardRef": "ref-1", "billingAmount": amount("XAF", minor),
        "amount": amount("XAF", minor),
        "lastOfAuthorisation": last,
    });
    if let Some(of) = of {
        request["authorisationRef"] = json!(of);
    }
    request
}

async fn clear(world: &World, reference: &str, of: Option<&str>, minor: i64) {
    let request = clearing(reference, of, minor, true);
    let answer = world.processor("HandleClearing", request).await;
    assert_eq!(answer.unwrap()["accepted"], true);
}

fn balance(world: &World) -> i64 {
    world.outside.get().balance[crate::world::WALLET]
}

fn row(world: &World, reference: &str) -> String {
    world.ask(&format!(
        "SELECT state || ' ' || cleared_minor FROM cards.authorisation \
         WHERE processor_ref = '{reference}'"
    ))
}

const DEBTS: &str = "SELECT coalesce(string_agg(amount_minor || ':' || remaining_minor || ':' \
                     || state, ' ' ORDER BY created_ms, id), '') FROM cards.debt";

// Verifies: CRD-045.
// Example: CRD-045/a.
// Example: CRD-045/b.
#[tokio::test(flavor = "multi_thread")]
async fn the_cleared_amount_is_booked_once_and_the_rest_released() {
    let world = World::seeded().await;
    assert_eq!(world.decided("ref-1", "a", 5_000).await, "approve");
    clear(&world, "c1", Some("a"), 4_000).await;
    assert_eq!(row(&world, "a"), "cleared 4000");
    assert_eq!(balance(&world), 6_000);
    assert_eq!(world.outside.get().released[0].1, 1_000);
    // Twice, with the same content and then with other content.
    clear(&world, "c1", Some("a"), 4_000).await;
    let changed = clearing("c1", Some("a"), 4_100, true);
    let changed = world.processor("HandleClearing", changed).await;
    assert_eq!(changed.unwrap_err(), "WLT-0002");
    assert_eq!(balance(&world), 6_000);
    assert_eq!(world.decided("ref-1", "b", 5_000).await, "approve");
    clear(&world, "c2", Some("b"), 5_800).await;
    assert_eq!(balance(&world), 200);
    assert!(world.outside.get().booked.contains_key("sample:c2:hold"));
    assert!(!world.outside.get().booked.contains_key("sample:c2:more"));
    assert_eq!(world.ask(DEBTS), "");
    assert_eq!(world.events("debtBooked"), "0");
}

// Verifies: CRD-045.
// Verifies: CRD-047.
#[tokio::test(flavor = "multi_thread")]
async fn above_the_tolerance_is_a_further_movement_with_an_alert() {
    let world = World::seeded().await;
    assert_eq!(world.decided("ref-1", "a", 1_000).await, "approve");
    clear(&world, "c1", Some("a"), 1_500).await;
    assert_eq!(world.outside.get().alerts, ["card.clearingUnexpected"]);
    assert!(world.outside.get().booked.contains_key("sample:c1:more"));
    assert_eq!(balance(&world), 8_500);
}

// Verifies: CRD-047.
// Example: CRD-047/a.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_missing_is_a_debt_and_is_never_refused() {
    let world = World::seeded().await;
    world
        .outside
        .get()
        .balance
        .insert(crate::world::WALLET.to_owned(), 2_000);
    clear(&world, "c1", None, 3_500).await;
    assert_eq!(balance(&world), 0);
    assert_eq!(world.ask(DEBTS), "1500:1500:open");
    assert_eq!(world.events("debtBooked"), "1");
    // While it is open: no payment, no new card, nothing wider.
    assert_eq!(world.decided("ref-1", "x", 1).await, "debt");
    let card_of = world.me("Request", order("VIRTUAL")).await;
    assert_eq!(card_of.unwrap_err(), "WLT-1919");
    let wider = json!({ "cardId": card(1), "abroad": true });
    assert_eq!(
        world.me("SetControls", wider).await.unwrap_err(),
        "WLT-1919"
    );
    // Another currency is not booked on a guess.
    let mut foreign = clearing("c2", None, 100, true);
    foreign["billingAmount"] = amount("KWD", 100);
    let foreign = world.processor("HandleClearing", foreign).await;
    assert_eq!(foreign.unwrap_err(), "WLT-0002");
    let stranger = clearing("c3", None, 100, true);
    let stranger = world.by(Who::Stranger, "HandleClearing", stranger).await;
    assert_eq!(stranger.unwrap_err(), "WLT-0004");
    assert_eq!(world.ask(DEBTS), "1500:1500:open");
}

// Verifies: CRD-048.
// Example: CRD-048/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_debt_is_recovered_once_oldest_first_and_never_from_held_money() {
    let world = World::seeded().await;
    assert_eq!(world.decided("ref-1", "h", 9_000).await, "approve");
    clear(&world, "c1", None, 1_500).await;
    clear(&world, "c2", None, 700).await;
    // 10000, of which 9000 are held: 1000 go to the first, the rest is missing.
    assert_eq!(world.ask(DEBTS), "500:500:open 700:700:open");
    world.run_due().await;
    assert_eq!(balance(&world), 9_000);
    assert_eq!(world.ask(DEBTS), "500:500:open 700:700:open");
    world
        .outside
        .get()
        .balance
        .insert(crate::world::WALLET.to_owned(), 19_000);
    tokio::join!(world.run_due(), world.run_due());
    world.run_due().await;
    world.run_due().await;
    assert_eq!(world.ask(DEBTS), "500:0:repaid 700:0:repaid");
    assert_eq!(balance(&world), 19_000 - 1_200);
}

// Verifies: CRD-047.
// Verifies: CRD-048.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_debts_and_recoveries() {
    let world = World::seeded().await;
    world
        .outside
        .get()
        .balance
        .insert(crate::world::WALLET.to_owned(), 0);
    clear(&world, "c1", None, 700).await;
    clear(&world, "c2", None, 300).await;
    for statement in [
        "UPDATE cards.debt SET remaining_minor = 0, state = 'repaid'",
        "UPDATE cards.debt SET state = 'written_off'",
        "INSERT INTO cards.recovery SELECT id, 1, 300, NULL, gen_random_uuid() FROM cards.debt \
         WHERE amount_minor = 300",
        "INSERT INTO cards.recovery SELECT id, 1, 701, NULL, gen_random_uuid() FROM cards.debt \
         WHERE amount_minor = 700",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
}

// Verifies: CRD-045.
// Verifies: CRD-017.
#[tokio::test(flavor = "multi_thread")]
async fn a_clearing_after_the_end_of_a_hold_is_booked() {
    let world = World::seeded().await;
    assert_eq!(world.decided("ref-1", "a", 1_000).await, "approve");
    let reversal = json!({ "reversalRef": "r", "authorisationRef": "a",
        "amount": amount("XAF", 1_000), "reason": "CARD_REVERSAL_REASON_MERCHANT" });
    world.processor("HandleReversal", reversal).await.unwrap();
    clear(&world, "c1", Some("a"), 1_000).await;
    assert_eq!(row(&world, "a"), "reversed 1000");
    assert_eq!(balance(&world), 9_000);
    assert_eq!(world.outside.get().alerts, ["card.clearingUnexpected"]);
    assert_eq!(world.decided("ref-1", "b", 1_000).await, "approve");
    world.after(core::time::Duration::from_hours(7 * 24));
    world.run_due().await;
    clear(&world, "c2", Some("b"), 1_000).await;
    assert_eq!(row(&world, "b"), "cleared 1000");
    assert_eq!(balance(&world), 8_000);
    // A clearing that is not booked stays due.
    world.outside.get().down = true;
    clear(&world, "c3", None, 100).await;
    assert_eq!(balance(&world), 8_000);
    world.outside.get().down = false;
    world.run_due().await;
    world.run_due().await;
    assert_eq!(balance(&world), 7_900);
}

fn stand_in(reference: &str, minor: i64, decided: &str) -> Value {
    let mut request = payment("ref-1", reference, minor);
    request["standIn"] = json!(true);
    request["decidedAt"] = json!(decided);
    request
}

// Verifies: CRD-050.
// Example: CRD-050/a.
#[tokio::test(flavor = "multi_thread")]
async fn stand_in_reports_are_booked_in_the_order_of_their_decisions() {
    let world = World::seeded().await;
    world.outside.get().stand_in_max = 100_000;
    for (reference, at) in [("late", "09:05"), ("early", "09:00")] {
        let report = stand_in(reference, 6_000, &format!("2026-12-01T{at}:00.000Z"));
        let answer = world.processor("HandleAuthorisation", report).await;
        assert_eq!(decision(&answer), "approve");
    }
    assert_eq!(world.outside.get().order.len(), 0);
    world.run_due().await;
    world.run_due().await;
    assert_eq!(row(&world, "early"), "held 0");
    // The second finds too little: it is booked all the same, the rest a debt.
    assert_eq!(row(&world, "late"), "cleared 6000");
    assert_eq!(world.ask(DEBTS), "2000:2000:open");
    let id = |reference: &str| {
        let question = "SELECT id::text || ':standin' FROM cards.authorisation WHERE processor_ref";
        world.ask(&format!("{question} = '{reference}'"))
    };
    let standins = |world: &World| {
        let order = world.outside.get().order.clone();
        let mine = |key: &String| key.ends_with(":standin");
        order.into_iter().filter(mine).collect::<Vec<_>>()
    };
    assert_eq!(standins(&world), [id("early"), id("late")]);
    assert_eq!(balance(&world), 6_000);
    // Its clearing books nothing a second time, and neither does the same report again.
    for _ in 0..2 {
        clear(&world, "c1", Some("late"), 6_000).await;
        assert!(!world.outside.get().booked.contains_key("sample:c1:more"));
    }
    world.run_due().await;
    assert!(!world.outside.get().booked.contains_key("sample:c1:more"));
    assert_eq!(
        world.ask("SELECT state || amount_minor FROM cards.clearing"),
        "booked0"
    );
    assert_eq!(world.outside.get().alerts.len(), 0);
}

// Verifies: CRD-050.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_for_a_payment_left_unanswered_keeps_its_hold() {
    let world = World::seeded().await;
    world.outside.get().silent_money = true;
    assert_eq!(world.decided("ref-1", "x", 100).await, "system");
    world.outside.get().silent_money = false;
    let report = stand_in("x", 100, "2026-12-01T09:00:00.000Z");
    let answer = world.processor("HandleAuthorisation", report).await;
    assert_eq!(decision(&answer), "approve");
    world.run_due().await;
    world.run_due().await;
    assert_eq!(row(&world, "x"), "held 0");
    assert_eq!(world.outside.get().holds.len(), 1);
}

// Verifies: CRD-049.
#[tokio::test(flavor = "multi_thread")]
async fn stand_in_above_its_limit_or_on_a_stopped_card_is_booked_and_alerted() {
    let world = World::seeded().await;
    let report = stand_in("s", 100, "2026-12-01T09:00:00.000Z");
    world
        .processor("HandleAuthorisation", report)
        .await
        .unwrap();
    assert_eq!(world.outside.get().alerts, ["card.standInAboveLimit"]);
    let mut without = stand_in("t", 100, "2026-12-01T09:00:00.000Z");
    without.as_object_mut().unwrap().remove("decidedAt");
    let without = world.processor("HandleAuthorisation", without).await;
    assert_eq!(without.unwrap_err(), "WLT-0002");
    world.outside.get().stand_in_max = 100_000;
    world
        .me("Freeze", json!({ "cardId": card(1) }))
        .await
        .unwrap();
    let change = json!({ "cardId": card(1), "online": false });
    world.me("SetControls", change).await.unwrap();
    world.run_due().await;
    assert_eq!(
        world.outside.get().controls.last().unwrap().stand_in,
        [0, 0]
    );
    let report = stand_in("u", 100, "2026-12-01T09:00:00.000Z");
    world
        .processor("HandleAuthorisation", report)
        .await
        .unwrap();
    assert_eq!(world.outside.get().alerts[1], "card.standInOnStoppedCard");
}
