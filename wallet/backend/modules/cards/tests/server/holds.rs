// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The life of a hold, the calendar of card limits and the race of a late answer.

use core::time::Duration;

use serde_json::json;

use crate::world::{Who, World, amount, card, decision, order, payment};

// Verifies: CRD-033.
#[tokio::test(flavor = "multi_thread")]
async fn day_and_month_of_a_limit_are_those_of_the_institution() {
    let world = World::seeded().await;
    // Fourteen hours ahead of UTC: it is 23:15 on the first day of the month there.
    world.outside.get().time_zone = Some("Etc/GMT-14".to_owned());
    let limit = json!({ "cardId": card(1), "limitDay": amount("XAF", 1_000) });
    world.me("SetLimits", limit).await.unwrap();
    assert_eq!(world.decided("ref-1", "a", 800).await, "approve");
    assert_eq!(world.decided("ref-1", "b", 800).await, "limit_day");
    world.after(Duration::from_hours(1));
    assert_eq!(world.decided("ref-1", "c", 800).await, "approve");
    let days = world.ask(
        "SELECT string_agg(day, ' ' ORDER BY day) FROM cards.authorisation \
         WHERE processor_ref IN ('a', 'c')",
    );
    assert_eq!(days, "2026-12-01 2026-12-02");
    // A zone that is not known is not guessed.
    world.outside.get().time_zone = Some("Nowhere".to_owned());
    assert!(world.pay("ref-1", "d", 1).await.is_err());
    assert_eq!(world.outside.get().holds.len(), 2);
}

// Verifies: CRD-046.
// Verifies: CRD-017.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_ends_by_time_and_a_single_use_card_with_it() {
    let world = World::seeded().await;
    world.outside.get().max_cards = Some(50);
    let made = world.me("Request", order("SINGLE_USE")).await.unwrap();
    let id = made["card"]["id"].as_str().unwrap().to_owned();
    let card_ref = world.ask(&format!(
        "SELECT processor_ref FROM cards.card WHERE id = '{id}'"
    ));
    assert_eq!(world.decided(&card_ref, "one", 100).await, "approve");
    let mut hotel = payment("ref-1", "stay", 200);
    hotel["merchant"]["category"] = json!("hotels");
    let answer = world.processor("HandleAuthorisation", hotel).await;
    assert_eq!(decision(&answer), "approve");
    let states = "SELECT string_agg(state, ' ' ORDER BY processor_ref) FROM cards.authorisation \
                  WHERE processor_ref IN ('one', 'stay')";
    world.after(Duration::from_secs(7 * 24 * 3_600 - 1));
    world.run_due().await;
    assert_eq!(world.ask(states), "held held");
    world.after(Duration::from_hours(7 * 24));
    world.run_due().await;
    assert_eq!(world.ask(states), "expired held");
    assert_eq!(world.outside.get().holds.len(), 1);
    let state = format!("SELECT state FROM cards.card WHERE id = '{id}'");
    assert_eq!(world.ask(&state), "cancelled");
    world.after(Duration::from_hours(30 * 24));
    world.run_due().await;
    assert_eq!(world.ask(states), "expired expired");
    assert!(world.outside.get().holds.is_empty());
}

/// Makes the commit of an approval last longer than the deadline of the answer.
const SLOW_COMMIT: &str = "
    CREATE FUNCTION cards.slow() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
    AS $$ BEGIN PERFORM pg_sleep(1.6); RETURN NEW; END $$;
    CREATE CONSTRAINT TRIGGER slow AFTER UPDATE ON cards.authorisation
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW
    WHEN (OLD.state = 'deciding' AND NEW.state = 'held') EXECUTE FUNCTION cards.slow()";

const ROW: &str = "SELECT state || ' ' || told::text FROM cards.authorisation \
                   WHERE processor_ref = 'late'";

// Verifies: CRD-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_yes_is_taken_back_and_a_later_repeat_gets_no() {
    let world = World::seeded().await;
    world.ask(SLOW_COMMIT);
    let first = world.pay("ref-1", "late", 100).await;
    assert!(first.is_err(), "{first:?}");
    assert_eq!(world.ask(ROW), "reversed false");
    assert_eq!(world.decided("ref-1", "late", 100).await, "system");
    assert!(world.outside.get().holds.is_empty());
}

// Verifies: CRD-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_that_was_told_yes_first_keeps_the_hold() {
    let world = World::seeded().await;
    world.ask(SLOW_COMMIT);
    // It comes while the first call waits for its commit, before that call gives up.
    let repeat = async {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let again = payment("ref-1", "late", 100);
        world.by(Who::Processor, "HandleAuthorisation", again).await
    };
    let (first, repeat) = tokio::join!(world.pay("ref-1", "late", 100), repeat);
    assert!(first.is_err(), "{first:?}");
    assert_eq!(decision(&repeat), "approve");
    assert_eq!(world.ask(ROW), "held true");
    assert_eq!(world.outside.get().holds.len(), 1);
}
