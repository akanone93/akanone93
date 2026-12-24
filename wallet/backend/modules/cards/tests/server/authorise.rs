// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision on a payment of a prepaid card.

use core::time::Duration;

use cards::ports::NoMoney;
use serde_json::{Value, json};

use crate::world::{FINE_WALLET, Who, World, amount, card, decision, order, payment};

fn reversal(reference: &str, of: &str, currency: &str, minor: i64) -> Value {
    json!({
        "reversalRef": reference, "authorisationRef": of, "amount": amount(currency, minor),
        "reason": "CARD_REVERSAL_REASON_MERCHANT",
    })
}

fn row(world: &World, reference: &str) -> String {
    world.ask(&format!(
        "SELECT state || ' ' || reversed_minor FROM cards.authorisation \
         WHERE processor_ref = '{reference}'"
    ))
}

// Verifies: CRD-040.
// Example: CRD-040/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_payments_at_once_do_not_spend_the_same_money() {
    let world = World::seeded().await;
    let (one, two) = tokio::join!(
        world.decided("ref-1", "a", 6_000),
        world.decided("ref-1", "b", 6_000),
    );
    let mut both = [one, two];
    both.sort();
    assert_eq!(both, ["approve", "funds"]);
    assert_eq!(world.outside.get().holds.len(), 1);
}

// Verifies: CRD-040.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_without_statement_or_from_another_processor_reserves_nothing() {
    let world = World::seeded().await;
    let mut unsigned = payment("ref-1", "u", 100);
    unsigned["statement"] = json!("");
    let answer = world.processor("HandleAuthorisation", unsigned).await;
    assert_eq!(answer.unwrap_err(), "WLT-0002");
    let foreign = world.by(
        Who::Stranger,
        "HandleAuthorisation",
        payment("ref-1", "f", 100),
    );
    assert_eq!(foreign.await.unwrap_err(), "WLT-0004");
    let unknown = world.pay("ref-99", "g", 100).await;
    assert_eq!(unknown.unwrap_err(), "WLT-0004");
    for (card_ref, reason) in [("ref-4", "card_state"), ("ref-8", "card_state")] {
        assert_eq!(world.decided(card_ref, card_ref, 100).await, reason);
    }
    assert_eq!(world.outside.get().holds.len(), 0);
}

// Verifies: CRD-041.
// Example: CRD-041/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_gets_the_same_answer_and_places_no_second_hold() {
    let world = World::seeded().await;
    let (one, two) = tokio::join!(
        world.decided("ref-1", "r", 6_000),
        world.decided("ref-1", "r", 6_000),
    );
    assert_eq!((one.as_str(), two.as_str()), ("approve", "approve"));
    let key = world.key();
    for _ in 0..2 {
        let again = payment("ref-1", "r", 6_000);
        let answer = world
            .send(Who::Processor, key, "HandleAuthorisation", again)
            .await;
        assert_eq!(decision(&answer), "approve");
    }
    assert_eq!(world.outside.get().holds.len(), 1);
    // Larger afterwards under the same reference: refused and alerted, the hold as it was.
    assert_eq!(world.decided("ref-1", "r", 9_000).await, "system");
    assert_eq!(world.outside.get().alerts, ["card.authorisationChanged"]);
    assert_eq!(world.outside.get().holds.values().next().unwrap().2, 6_000);
    assert_eq!(row(&world, "r"), "held 0");
    // A raise of its own counts with the first one for the limit of one payment.
    let limit = json!({ "cardId": card(1), "limitPayment": amount("XAF", 7_000) });
    world.me("SetLimits", limit).await.unwrap();
    let mut raise = payment("ref-1", "r2", 1_500);
    raise["increasesRef"] = json!("r");
    let answer = world.processor("HandleAuthorisation", raise).await;
    assert_eq!(decision(&answer), "limit_payment");
}

// Verifies: CRD-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_in_the_middle_leaves_no_second_hold_and_a_no() {
    let world = World::seeded().await;
    world.ask(
        "CREATE FUNCTION cards.kill_process() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
         AS $$ BEGIN PERFORM pg_terminate_backend(pg_backend_pid()); RETURN NEW; END $$;
         CREATE TRIGGER kill BEFORE UPDATE ON cards.authorisation
         FOR EACH ROW EXECUTE FUNCTION cards.kill_process()",
    );
    let stopped = world.pay("ref-1", "k", 100).await;
    assert!(stopped.is_err(), "{stopped:?}");
    world.ask("DROP TRIGGER kill ON cards.authorisation");
    assert_eq!(row(&world, "k"), "deciding 0");
    assert_eq!(world.decided("ref-1", "k", 100).await, "system");
    world.run_due().await;
    assert_eq!(row(&world, "k"), "refused 0");
    assert_eq!(world.outside.get().holds.len(), 0);
}

// Verifies: CRD-042.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_known_in_time_is_a_no() {
    let world = World::seeded().await;
    world.outside.get().silent_money = true;
    assert_eq!(world.decided("ref-1", "silent", 100).await, "system");
    world.outside.get().silent_money = false;
    // The money is held, but the answer of movement comes after the deadline.
    world.outside.get().pay_delay = Duration::from_millis(1_500);
    assert_eq!(world.decided("ref-1", "slow", 100).await, "system");
    world.run_due().await;
    assert_eq!(world.outside.get().holds.len(), 0);
    assert_eq!(row(&world, "slow"), "refused 0");
}

// Verifies: CRD-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_is_written_too_late_is_never_sent_and_is_taken_back() {
    let world = World::seeded().await;
    world.ask(
        "CREATE FUNCTION cards.sleep() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
         AS $$ BEGIN PERFORM pg_sleep(1.2); RETURN NEW; END $$;
         CREATE TRIGGER slow BEFORE INSERT ON cards.request
         FOR EACH ROW WHEN (NEW.answer LIKE '%APPROVE%') EXECUTE FUNCTION cards.sleep()",
    );
    let late = world.pay("ref-1", "late", 100).await;
    assert_eq!(late.unwrap_err(), "WLT-0011");
    world.ask("DROP TRIGGER slow ON cards.request");
    world.run_due().await;
    assert_eq!(world.outside.get().holds.len(), 0);
    assert_eq!(world.decided("ref-1", "late", 100).await, "system");
}

// Verifies: CRD-043.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_says_why_and_tells_the_holder() {
    let world = World::seeded().await;
    for (n, (why, reason)) in [
        (NoMoney::BankLimit, "bank_limit"),
        (NoMoney::Risk, "risk"),
        (NoMoney::System, "system"),
    ]
    .into_iter()
    .enumerate()
    {
        world.outside.get().no_money = Some(why);
        assert_eq!(world.decided("ref-1", &format!("n{n}"), 100).await, reason);
    }
    assert_eq!(world.events("paymentRefused"), "3");
    let listed = world.by(
        Who::Staff,
        "ListAuthorisations",
        json!({ "cardId": card(1) }),
    );
    let listed = listed.await.unwrap();
    assert_eq!(listed["entries"].as_array().map_or(0, Vec::len), 4);
}

// Verifies: CRD-044.
#[tokio::test(flavor = "multi_thread")]
async fn a_reversed_part_is_released_once_however_often_it_is_said() {
    let world = World::seeded().await;
    assert_eq!(world.decided("ref-1", "v", 1_000).await, "approve");
    let part = reversal("part", "v", "XAF", 300);
    let (one, two) = tokio::join!(
        world.processor("HandleReversal", part.clone()),
        world.processor("HandleReversal", part.clone()),
    );
    one.unwrap();
    two.unwrap();
    world.processor("HandleReversal", part).await.unwrap();
    assert_eq!(row(&world, "v"), "held 300");
    let released = world.outside.get().released.clone();
    assert!(
        released
            .iter()
            .all(|r| *r == ("sample:part".to_owned(), 300)),
        "{released:?}"
    );
    // More than is left releases what is left.
    world
        .processor("HandleReversal", reversal("rest", "v", "XAF", 5_000))
        .await
        .unwrap();
    assert_eq!(row(&world, "v"), "reversed 1000");
    let after = reversal("after", "v", "XAF", 100);
    world.processor("HandleReversal", after).await.unwrap();
    assert_eq!(row(&world, "v"), "reversed 1000");
}

// Verifies: CRD-044.
#[tokio::test(flavor = "multi_thread")]
async fn a_reversal_out_of_order_or_in_another_currency_releases_nothing_wrong() {
    let world = World::seeded().await;
    let early = world
        .processor("HandleReversal", reversal("e", "x", "XAF", 100))
        .await;
    assert_eq!(early.unwrap_err(), "WLT-0004");
    let mut foreign = payment("ref-1", "x", 600);
    foreign["amount"] = amount("EUR", 100);
    world
        .processor("HandleAuthorisation", foreign)
        .await
        .unwrap();
    let part = world
        .processor("HandleReversal", reversal("p", "x", "EUR", 50))
        .await;
    assert_eq!(part.unwrap_err(), "WLT-0002");
    let whole = reversal("w", "x", "EUR", 100);
    world.processor("HandleReversal", whole).await.unwrap();
    assert_eq!(row(&world, "x"), "reversed 600");
}

// Verifies: CRD-040.
// Verifies: CRD-033.
#[tokio::test(flavor = "multi_thread")]
async fn currencies_with_no_and_three_decimals_stay_apart() {
    let world = World::seeded().await;
    world.outside.get().max_cards = Some(50);
    let mut request = order("VIRTUAL");
    request["fundingRef"] = json!(FINE_WALLET);
    let made = world.me("Request", request).await.unwrap();
    let id = made["card"]["id"].as_str().unwrap().to_owned();
    let card_ref = world.ask(&format!(
        "SELECT processor_ref FROM cards.card WHERE id = '{id}'"
    ));
    // The amount of the card of a wallet in XAF is not that of one in KWD.
    assert_eq!(world.decided(&card_ref, "xaf", 100).await, "system");
    let mut fine = payment(&card_ref, "kwd", 0);
    fine["billingAmount"] = amount("KWD", 1_234);
    fine["amount"] = amount("XAF", 2_400);
    let answer = world.processor("HandleAuthorisation", fine).await.unwrap();
    assert_eq!(answer["approvedAmount"], amount("KWD", 1_234));
    assert_eq!(world.outside.get().holds.values().next().unwrap().2, 1_234);
}

// Verifies: CRD-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_that_was_committed_after_the_deadline_is_reversed() {
    let world = World::seeded().await;
    // The commit itself is slow: the yes is stored although nobody waits for it any more.
    world.ask(
        "CREATE FUNCTION cards.sleep() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
         AS $$ BEGIN PERFORM pg_sleep(1.2); RETURN NEW; END $$;
         CREATE CONSTRAINT TRIGGER slow AFTER UPDATE ON cards.authorisation
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.state = 'held')
         EXECUTE FUNCTION cards.sleep()",
    );
    let late = world.pay("ref-1", "slow", 100).await;
    assert_eq!(late.unwrap_err(), "WLT-0011");
    assert_eq!(row(&world, "slow"), "reversed 100");
    world.run_due().await;
    assert_eq!(world.outside.get().holds.len(), 0);
    assert_eq!(world.decided("ref-1", "slow", 100).await, "system");
}
