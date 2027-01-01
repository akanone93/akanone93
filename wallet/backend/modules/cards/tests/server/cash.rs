// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cash from a machine with a code: the order, its code, the machine, its report and the money.

use core::time::Duration;

use cards::ports::CashHold;
use serde_json::{Value, json};

use crate::world::{Answer, MOVEMENT, WALLET, Who, World, amount, code_mark};

/// An order of a person whose money is reserved and whose code was shown.
struct Ordered {
    id: String,
    number: String,
    code: String,
}

impl World {
    async fn order_cash(&self, minor: i64) -> Answer {
        let request = json!({"walletId": WALLET, "amount": amount("XAF", minor)});
        self.by(Who::Session, "PrepareCash", request).await
    }

    /// The person has confirmed the offer, and this movement holds the money.
    fn reserved(&self, prepared: &Value, movement: &str) {
        let quote = prepared["quote"]["quoteId"].as_str().unwrap().to_owned();
        let hold = CashHold::Held(movement.to_owned());
        self.outside.get().cash_holds.insert(quote, hold);
    }

    async fn code(&self, key: u32, id: &str) -> Answer {
        let request = json!({ "orderId": id });
        self.send(Who::Session, key, "ShowCashCode", request).await
    }

    /// An order with its code, whose money the movement with this last digit holds.
    async fn ready_cash(&self, minor: i64, n: u32) -> Ordered {
        let prepared = self.order_cash(minor).await.unwrap();
        self.reserved(&prepared, &movement(n));
        let id = prepared["order"]["orderId"].as_str().unwrap().to_owned();
        let shown = self.code(self.key(), &id).await.unwrap();
        Ordered {
            id,
            number: shown["order"]["number"].as_str().unwrap().to_owned(),
            code: shown["code"].as_str().unwrap().to_owned(),
        }
    }

    async fn machine(&self, machine: &str, reference: &str, typed: (&str, &str, i64)) -> Answer {
        let (number, code, minor) = typed;
        let request = json!({"requestRef": reference, "number": number, "code": code,
            "amount": amount("XAF", minor), "machineRef": machine, "statement": "c3Q="});
        self.processor("HandleCashRequest", request).await
    }

    /// Whether a machine may give the cash.
    async fn gives(&self, machine: &str, reference: &str, typed: (&str, &str, i64)) -> bool {
        let answer = self.machine(machine, reference, typed).await.unwrap();
        let yes = answer["decision"] == "CARD_DECISION_APPROVE";
        // A no says nothing else.
        assert_eq!(answer.as_object().unwrap().len(), if yes { 2 } else { 1 });
        yes
    }

    async fn reports(&self, reference: &str, given: Option<i64>) -> Answer {
        let mut request = json!({"requestRef": reference, "statement": "c3Q="});
        if let Some(minor) = given {
            request["given"] = amount("XAF", minor);
        }
        self.processor("HandleCashReport", request).await
    }

    fn cash_state(&self, id: &str) -> String {
        self.ask(&format!(
            "SELECT state || ' ' || money FROM cards.cash_order WHERE id = '{id}'"
        ))
    }

    /// The names of the events of an order, with what they say about its end.
    fn cash_events(&self, id: &str) -> String {
        self.ask(&format!(
            "SELECT coalesce(string_agg(kind || coalesce(' ' || (data::jsonb->>'reason'), ''), \
             ', '), '') FROM cards.kit_outbox WHERE subject = '{id}'"
        ))
    }

    fn cash_told(&self) -> Vec<(String, i64, Option<i64>)> {
        self.outside.get().cash_told.clone()
    }
}

fn movement(n: u32) -> String {
    let kept = MOVEMENT.len() - 1;
    format!("{}{n}", MOVEMENT.get(..kept).unwrap())
}

/// A code that is not the one of the order.
fn wrong(order: &Ordered) -> String {
    let other = (order.code.parse::<u32>().unwrap() + 1) % 1_000_000;
    format!("{other:06}")
}

// Verifies: CRD-080, CRD-081, CRD-083, CRD-084.
#[tokio::test(flavor = "multi_thread")]
async fn cash_is_ordered_shown_once_given_once_and_booked_once() {
    let world = World::empty().await;
    let prepared = world.order_cash(1_000).await.unwrap();
    assert_eq!(prepared["quote"]["content"]["act"], "cash_out");
    assert_eq!(prepared["order"]["total"], amount("XAF", 1_010));
    let id = prepared["order"]["orderId"].as_str().unwrap();
    // No code exists before the money is reserved.
    assert_eq!(world.code(900, id).await.unwrap_err(), "WLT-1924");
    world.reserved(&prepared, &movement(1));
    let shown = world.code(901, id).await.unwrap();
    let code = shown["code"].as_str().unwrap();
    let number = shown["order"]["number"].as_str().unwrap();
    assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()));
    assert!(number.len() == 9 && number.bytes().all(|b| b.is_ascii_digit()));
    // The answer may be lost: the same request gets it again, no other one does.
    assert_eq!(world.code(901, id).await.unwrap(), shown);
    assert_eq!(world.code(902, id).await.unwrap_err(), "WLT-1923");
    let foreign = world.send(Who::Other, 903, "ShowCashCode", json!({ "orderId": id }));
    assert_eq!(foreign.await.unwrap_err(), "WLT-0004");
    // Only a keyed hash of it is stored, and the answers of the requests do not hold it.
    let hash = world.ask("SELECT code_hash FROM cards.cash_order");
    assert_eq!(hash, code_mark(id, code));
    let answers = world.ask("SELECT string_agg(r::text, ' ') FROM cards.request AS r");
    assert!(!answers.contains(&format!("\"{code}\"")) && !answers.contains("\"code\""));
    let list = world.by(Who::Session, "ListCashOrders", json!({})).await;
    let list = list.unwrap();
    assert_eq!(list["orders"][0]["number"], number);
    assert!(list["orders"][0].get("code").is_none());

    let typed = (number, code, 1_000);
    assert!(world.gives("m-1", "q-1", typed).await);
    // The same question has the same answer, another one never gets a second yes.
    assert!(world.gives("m-1", "q-1", typed).await);
    assert!(!world.gives("m-1", "q-2", typed).await);
    assert!(!world.gives("m-2", "q-3", typed).await);
    let other = world.machine("m-1", "q-1", (number, code, 500)).await;
    assert_eq!(other.unwrap_err(), "WLT-0007");
    assert_eq!(world.cash_state(id), "asked open");
    world.reports("q-1", Some(1_000)).await.unwrap();
    world.reports("q-1", Some(1_000)).await.unwrap();
    assert_eq!(world.cash_state(id), "given due");
    assert_eq!(world.cash_events(id), "card.cashGiven.v1");
    // An answer of movement that is lost is asked for again with the same word.
    world.outside.get().silent_money = true;
    world.run_due().await;
    assert_eq!(world.cash_state(id), "given due");
    world.outside.get().silent_money = false;
    world.after(Duration::from_mins(2));
    world.run_due().await;
    world.after(Duration::from_hours(48));
    world.run_due().await;
    assert_eq!(world.cash_state(id), "given done");
    let told = (movement(1), 1_000, Some(1_000));
    assert_eq!(world.cash_told(), [told.clone(), told]);
    assert_eq!(world.outside.get().alerts, [""; 0]);
}

// Verifies: CRD-082.
#[tokio::test(flavor = "multi_thread")]
async fn wrong_codes_end_the_order_and_count_for_the_person_and_the_machine() {
    let world = World::empty().await;
    let order = world.ready_cash(1_000, 1).await;
    let bad = wrong(&order);
    for n in 0..3 {
        let reference = format!("bad-{n}");
        let machine = format!("m-{n}");
        assert!(
            !world
                .gives(&machine, &reference, (&order.number, &bad, 1_000))
                .await
        );
        // A repeat of the question is no further attempt.
        assert!(
            !world
                .gives(&machine, &reference, (&order.number, &bad, 1_000))
                .await
        );
        let state = if n < 2 { "ready open" } else { "locked due" };
        assert_eq!(world.cash_state(&order.id), state);
    }
    let right = (order.number.as_str(), order.code.as_str(), 1_000);
    assert!(!world.gives("m-9", "late", right).await);
    assert_eq!(
        world.cash_events(&order.id),
        "card.cashEnded.v1 wrong_codes"
    );
    world.run_due().await;
    assert_eq!(world.cash_told(), [(movement(1), 1_000, None)]);
    // A new order of the same person within the window gets no new attempts.
    let second = world.ready_cash(1_000, 2).await;
    let bad = wrong(&second);
    assert!(
        !world
            .gives("m-8", "again", (&second.number, &bad, 1_000))
            .await
    );
    assert_eq!(world.cash_state(&second.id), "locked due");
    world.after(Duration::from_mins(61));
    world.run_due().await;
    let third = world.ready_cash(1_000, 3).await;
    let bad = wrong(&third);
    assert!(
        !world
            .gives("m-7", "later", (&third.number, &bad, 1_000))
            .await
    );
    assert_eq!(world.cash_state(&third.id), "ready open");

    // A machine that guesses numbers gets a no to everything, also to the right code.
    let right = (third.number.as_str(), third.code.as_str(), 1_000);
    for n in 0..10 {
        let guess = format!("{n:09}");
        assert!(
            !world
                .gives("guess", &format!("g-{n}"), (&guess, "000000", 1_000))
                .await
        );
    }
    assert!(!world.gives("guess", "g-right", right).await);
    assert!(world.gives("honest", "h-right", right).await);
}

// Verifies: CRD-083, CRD-085.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_machines_or_a_cancellation_at_once_exactly_one_wins() {
    let world = World::empty().await;
    for round in 1..5 {
        let order = world.ready_cash(1_000, round).await;
        let typed = (order.number.as_str(), order.code.as_str(), 1_000);
        let (one, two) = (format!("a-{round}"), format!("b-{round}"));
        let cancel = world.by(Who::Session, "CancelCash", json!({"orderId": order.id}));
        let (first, second, cancelled) = tokio::join!(
            world.gives("m-1", &one, typed),
            world.gives("m-2", &two, typed),
            cancel
        );
        let won = u32::from(first) + u32::from(second) + u32::from(cancelled.is_ok());
        assert_eq!(won, 1, "{first} {second} {cancelled:?}");
        if let Err(code) = cancelled {
            assert_eq!(code, "WLT-1923");
            let asked = if first { one } else { two };
            world.reports(&asked, None).await.unwrap();
        }
        world.run_due().await;
        // The machine that gave nothing and the cancellation both free the money.
        let told = world.cash_told();
        assert_eq!(told.last(), Some(&(movement(round), 1_000, None)));
        assert_eq!(told.len(), usize::try_from(round).unwrap());
    }
}

// Verifies: CRD-080, CRD-085.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_ends_by_time_and_only_a_known_end_frees_the_money() {
    let world = World::empty().await;
    let order = world.ready_cash(1_000, 1).await;
    // One order at a time.
    assert_eq!(world.order_cash(1_000).await.unwrap_err(), "WLT-1923");
    let cancelled = json!({ "orderId": order.id });
    for _ in 0..2 {
        let done = world
            .by(Who::Session, "CancelCash", cancelled.clone())
            .await;
        assert_eq!(done.unwrap()["order"]["state"], "CARD_CASH_STATE_CANCELLED");
    }
    assert_eq!(world.cash_events(&order.id), "card.cashEnded.v1 cancelled");
    // An offer that nobody confirmed makes room, and nothing is promised or said about it.
    let first = world.order_cash(1_000).await.unwrap();
    let second = world.order_cash(1_500).await.unwrap();
    let id = |of: &Value| of["order"]["orderId"].as_str().unwrap().to_owned();
    assert_eq!(world.cash_state(&id(&first)), "cancelled due");
    assert_eq!(world.code(950, &id(&first)).await.unwrap_err(), "WLT-1923");
    world.run_due().await;
    assert_eq!(world.cash_told(), [(movement(1), 1_000, None)]);
    // It was confirmed after all: its money is freed.
    world.reserved(&first, &movement(2));
    world.after(Duration::from_mins(2));
    world.run_due().await;
    assert_eq!(world.cash_state(&id(&first)), "cancelled done");
    assert_eq!(world.cash_told().last(), Some(&(movement(2), 1_000, None)));
    assert_eq!(world.cash_events(&id(&first)), "");
    // The other offer runs out.
    world.reserved(&second, &movement(3));
    world.after(Duration::from_hours(24));
    assert_eq!(world.code(951, &id(&second)).await.unwrap_err(), "WLT-1923");
    world.run_due().await;
    assert_eq!(world.cash_state(&id(&second)), "expired done");
    assert_eq!(world.cash_told().len(), 3);
    let none = CashHold::Over;
    let quote = second["quote"]["quoteId"].as_str().unwrap().to_owned();
    world.outside.get().cash_holds.insert(quote, none);
}

// Verifies: CRD-085.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_ends_to_the_millisecond() {
    let world = World::empty().await;
    let order = world.ready_cash(1_000, 1).await;
    let typed = (order.number.as_str(), order.code.as_str(), 1_000);
    world.after(Duration::from_hours(24));
    assert!(!world.gives("m-1", "late", typed).await);
    world.after(Duration::from_hours(24) - Duration::from_millis(1));
    assert!(world.gives("m-1", "last", typed).await);
}

// Verifies: CRD-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_report_is_asked_for_and_the_money_waits_until_somebody_knows() {
    let world = World::empty().await;
    let order = world.ready_cash(1_000, 1).await;
    let typed = (order.number.as_str(), order.code.as_str(), 1_000);
    assert!(world.gives("m-1", "q-1", typed).await);
    world.after(Duration::from_mins(6));
    world.run_due().await;
    world.after(Duration::from_hours(25));
    world.run_due().await;
    assert_eq!(world.cash_state(&order.id), "asked open");
    assert_eq!(world.cash_told(), []);
    assert_eq!(world.outside.get().alerts, ["card.cashUnclear"]);
    // More than was reserved is never booked.
    world.outside.get().cash_outcome = Some(1_001);
    world.after(Duration::from_hours(26));
    world.run_due().await;
    assert_eq!(world.cash_state(&order.id), "asked open");
    assert_eq!(
        world.outside.get().alerts.pop().unwrap(),
        "card.cashContradiction"
    );
    // A part was given: the rest is freed with the same word.
    world.outside.get().cash_outcome = Some(600);
    world.after(Duration::from_hours(27));
    world.run_due().await;
    assert_eq!(world.cash_state(&order.id), "given due");
    world.after(Duration::from_hours(28));
    world.run_due().await;
    assert_eq!(world.cash_state(&order.id), "given done");
    assert_eq!(world.cash_told(), [(movement(1), 1_000, Some(600))]);
    // A later word that says something else changes nothing and is for the staff.
    world.outside.get().alerts.clear();
    world.reports("q-1", Some(600)).await.unwrap();
    assert_eq!(world.outside.get().alerts, [""; 0]);
    world.reports("q-1", None).await.unwrap();
    assert_eq!(world.outside.get().alerts, ["card.cashContradiction"]);
    for (given, alerts) in [(Some(500), 2), (None, 2)] {
        let unknown = world.reports("unknown", given).await;
        assert_eq!(unknown.unwrap_err(), "WLT-0004");
        assert_eq!(world.outside.get().alerts.len(), alerts);
    }
    assert_eq!(world.cash_state(&order.id), "given done");
}

// Verifies: CRD-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_gave_nothing_frees_the_whole_money() {
    let world = World::empty().await;
    let order = world.ready_cash(1_000, 1).await;
    let typed = (order.number.as_str(), order.code.as_str(), 1_000);
    assert!(world.gives("m-1", "q-1", typed).await);
    world.outside.get().cash_outcome = Some(0);
    world.after(Duration::from_mins(6));
    world.run_due().await;
    world.after(Duration::from_hours(1));
    world.run_due().await;
    assert_eq!(world.cash_told(), [(movement(1), 1_000, None)]);
    assert_eq!(world.outside.get().alerts, [""; 0]);
}

// Verifies: CRD-080.
#[tokio::test(flavor = "multi_thread")]
async fn cash_is_off_without_a_partner_and_no_unsound_offer_is_shown() {
    let world = World::empty().await;
    let order = world.ready_cash(1_000, 1).await;
    world.outside.get().no_cash = true;
    assert_eq!(world.order_cash(1_000).await.unwrap_err(), "WLT-1921");
    let typed = (order.number.as_str(), order.code.as_str(), 1_000);
    assert!(!world.gives("m-1", "off", typed).await);
    // What was ordered before still ends, and its money comes back.
    world
        .by(Who::Session, "CancelCash", json!({"orderId": order.id}))
        .await
        .unwrap();
    world.run_due().await;
    assert_eq!(world.cash_state(&order.id), "cancelled done");
    world.outside.get().no_cash = false;
    for (minor, code) in [(0, "WLT-0002"), (-500, "WLT-0002"), (501, "WLT-1922")] {
        assert_eq!(world.order_cash(minor).await.unwrap_err(), code);
    }
    let fine = json!({"walletId": WALLET, "amount": amount("KWD", 1_000)});
    let fine = world.by(Who::Session, "PrepareCash", fine).await;
    assert_eq!(fine.unwrap_err(), "WLT-0002");
    // An offer that counts longer than the institution allows is not handed on.
    world.outside.get().cash_longer = Duration::from_mins(2);
    assert!(world.order_cash(1_000).await.is_err());
    assert_eq!(world.ask("SELECT count(*) FROM cards.cash_order"), "1");
}

// Verifies: CRD-083, CRD-085.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_what_a_changed_program_would_do() {
    let world = World::empty().await;
    let order = world.ready_cash(1_000, 1).await;
    let id = &order.id;
    let set = |what: &str| {
        world.as_module(&format!(
            "UPDATE cards.cash_order SET {what} WHERE id = '{id}'"
        ))
    };
    for what in [
        "amount_minor = 2000, total_minor = 2010",
        "ends_ms = ends_ms + 1",
        "code_hash = repeat('0', 64)",
        "state = 'given', given_minor = 1000, money = 'due', asked_ms = 1",
        "state = 'quoted'",
        "state = 'cancelled'",
        "party_id = 'pty_01jv000000e00800000000000g'",
    ] {
        assert!(set(what).is_err(), "{what}");
    }
    let question = |reference: &str| {
        world.as_module(&format!(
            "INSERT INTO cards.cash_question (connector, request_ref, content, order_id, \
             asked_ms) VALUES ('sample', '{reference}', repeat('0', 64), '{id}', 5)"
        ))
    };
    // No yes without an order that was moved to it, and no second one.
    assert!(question("one").is_err());
    set("state = 'asked', asked_ms = 5").unwrap();
    question("one").unwrap();
    assert!(question("two").is_err());
    assert!(set("state = 'given', given_minor = 1001, money = 'due'").is_err());
    set("state = 'not_given', money = 'due'").unwrap();
    assert!(set("state = 'given', given_minor = 1000").is_err());
    set("money = 'done'").unwrap();
    assert!(set("money = 'due'").is_err());
    assert!(world.as_module("DELETE FROM cards.cash_order").is_err());
    assert!(world.as_module("DELETE FROM cards.cash_question").is_err());
}
