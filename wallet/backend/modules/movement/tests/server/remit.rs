// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `remit_out`: exchange and sending in one movement, booked when the partner confirms the
//! amount in the currency of the receiver.

use std::sync::atomic::Ordering;

use kit_contract::EntityRef;
use kit_ids::{OutsideAccountId, WalletId};
use kit_money::Money;
use movement::{
    Class, Fault, Movement, MovementAmountMode, MovementEndpoint, MovementEndpointKind,
    MovementQuote, MovementState, QuoteRequest, op,
};

use crate::exchange::rate;
use crate::fixtures::usd;
use crate::sea::{Say, uuid};
use crate::world::{Person, World, code, key, money};

const SENT: i64 = 57_250;
/// The amount with the fee of 5.00 and its tax.
const TOTAL: i64 = SENT + 575;
const ARRIVES: i64 = 989;

async fn world() -> (World, Person) {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    rate(&world, "57.25").await;
    (world, alice)
}

async fn quote(world: &World, who: &Person, to: OutsideAccountId) -> Result<MovementQuote, Fault> {
    let endpoint = |kind, reference: String| MovementEndpoint {
        kind,
        reference: Some(EntityRef::parse(&reference).unwrap()),
        account_id: None,
        account_code: None,
    };
    let wallet: WalletId = who.wallet;
    let request = QuoteRequest {
        movement_type: code("remit_out"),
        source: endpoint(MovementEndpointKind::Wallet, wallet.to_string()),
        destination: endpoint(MovementEndpointKind::ExternalAccount, to.to_string()),
        amount_mode: MovementAmountMode::Send,
        amount: money(SENT),
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: None,
        counter: None,
        counter_receiver: None,
    };
    let of_key = key(world.next());
    let admitted = world.admitted::<op::Quote>(who, None, of_key).unwrap();
    let mut context = world.context();
    let quoted = world.engine.quote(&mut context, &admitted, request).await?;
    Ok(quoted.quote)
}

async fn send(world: &World, who: &Person, says: Say) -> Movement {
    let quote = quote(world, who, world.payee(who)).await.unwrap();
    world.outside.sea.send_says.lock().unwrap().push_back(says);
    let of_key = key(world.next());
    world.submit(who, &quote, of_key, true).await.unwrap()
}

fn lines(world: &World, of: &Movement) -> String {
    let id = uuid(of.movement_id);
    world.db.ask(&format!(
        "SELECT coalesce(string_agg(a.code || ' ' || l.side || ' ' || l.amount || ' ' \
         || l.currency, ', ' ORDER BY l.currency, a.code, l.side, l.amount), '') \
         FROM ledger.line AS l JOIN ledger.journal AS j ON j.id = l.journal_id \
         JOIN ledger.account AS a ON a.id = l.account_id WHERE j.movement_id = '{id}'"
    ))
}

// Verifies: MOV-100, TRF-031, PRL-020. The quote shows rate, margin and what arrives; the (I).
// partner is asked for that amount, and its confirmation books both currencies at once.
#[tokio::test(flavor = "multi_thread")]
async fn money_abroad_is_exchanged_and_sent_in_one_movement() {
    let (world, alice) = world().await;
    let quoted = quote(&world, &alice, world.payee(&alice)).await.unwrap();
    assert_eq!(quoted.received, Money::new(usd(), ARRIVES));
    assert_eq!(quoted.total, money(TOTAL));
    assert_eq!(quoted.rate.unwrap().value_text(), "0.017292576419");
    let margin = quoted.charges.iter().find(|c| c.code.as_str() == "margin");
    assert_eq!(margin.unwrap().amount, money(572));
    let shown = quoted.content.as_ref().unwrap();
    assert_eq!(shown.act.as_str(), "payment_send");
    assert_eq!(shown.rows.len(), 8);
    world
        .outside
        .sea
        .send_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Done));
    let of_key = key(world.next());
    let done = world.submit(&alice, &quoted, of_key, true).await.unwrap();
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(done.received, Money::new(usd(), ARRIVES));
    assert_eq!(world.outside.sea.sent.lock().unwrap()[0].2, ARRIVES);
    assert_eq!(world.available(alice.wallet).await, 1_000_000 - TOTAL);
    let booked = lines(&world, &done);
    for line in [
        "2000 debit 57825 ETB",
        "1400 credit 56678 ETB",
        "4100 credit 572 ETB",
        "4000 credit 500 ETB",
        "2500.service credit 75 ETB",
        "1400 debit 989 USD",
        "2420 credit 989 USD",
    ] {
        assert!(booked.contains(line), "{line}: {booked}");
    }
    assert_eq!(booked.matches(", ").count(), 6, "{booked}");
}

// Verifies: MOV-021, MOV-022, TRF-035. A partner that confirms another amount or another (C).
// currency books nothing; a refusal gives all the money back.
#[tokio::test(flavor = "multi_thread")]
async fn a_partner_that_says_something_else_books_nothing() {
    let (world, alice) = world().await;
    for says in [
        Say::OtherAmount(Class::Done),
        Say::OtherCurrency(Class::Done),
    ] {
        let waits = send(&world, &alice, says).await;
        assert_eq!(waits.state, MovementState::Pending, "{says:?}");
        assert_eq!(lines(&world, &waits).trim(), "");
    }
    assert_eq!(world.available(alice.wallet).await, 1_000_000 - 2 * TOTAL);
    let refused = send(&world, &alice, Say::Is(Class::Refused)).await;
    assert_eq!(refused.state, MovementState::Failed);
    assert_eq!(world.available(alice.wallet).await, 1_000_000 - 2 * TOTAL);
}

// Verifies: TRF-030, MOV-013. A receiver who is now paid in another currency than quoted is (I).
// sent nothing, and a receiver in the home currency is not quoted.
#[tokio::test(flavor = "multi_thread")]
async fn a_receiver_in_another_currency_than_quoted_gets_nothing() {
    let (world, alice) = world().await;
    let to = world.payee(&alice);
    let quoted = quote(&world, &alice, to).await.unwrap();
    world.outside.sea.paid_home.store(true, Ordering::SeqCst);
    assert!(quote(&world, &alice, to).await.is_err());
    let of_key = key(world.next());
    let refused = world.submit(&alice, &quoted, of_key, true).await.unwrap();
    assert_eq!(refused.state, MovementState::Refused);
    assert_eq!(world.available(alice.wallet).await, 1_000_000);
    assert!(world.outside.sea.sent.lock().unwrap().is_empty());
}

// Verifies: MOV-012, MOV-023. The program ends at each step: the request leaves at most once (F).
// and the journal stands once or not at all.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_abroad_sends_and_books_at_most_once() {
    let (world, alice) = world().await;
    let count = |question: &str| world.number(question);
    let completed = "SELECT count(*) FROM movement.movement WHERE state = 'completed'";
    for nth in 1..=10 {
        let quoted = quote(&world, &alice, world.payee(&alice)).await.unwrap();
        world.engine.stop_at(nth);
        world
            .outside
            .sea
            .send_says
            .lock()
            .unwrap()
            .push_back(Say::Is(Class::Done));
        let of_key = key(world.next());
        let _ = world.submit(&alice, &quoted, of_key, true).await;
        world.engine.stop_at(0);
        world
            .outside
            .sea
            .send_says
            .lock()
            .unwrap()
            .push_back(Say::Is(Class::Done));
        world.work().await;
        world.outside.sea.send_says.lock().unwrap().clear();
        let booked = count("SELECT count(*) FROM ledger.line WHERE currency = 'USD'");
        assert_eq!(booked, 2 * count(completed), "{nth}");
        let sent = world.outside.sea.sent.lock().unwrap().len();
        assert!(i64::try_from(sent).unwrap() <= nth.into(), "{nth}");
        let requests = count("SELECT count(DISTINCT movement_id) FROM movement.sent");
        assert!(i64::try_from(sent).unwrap() <= requests, "{nth}");
    }
    assert!(count(completed) > 0);
    let unbalanced = "SELECT count(*) FROM (SELECT currency FROM ledger.line GROUP BY currency \
         HAVING sum(CASE WHEN side = 'debit' THEN amount ELSE -amount END) <> 0) AS u";
    assert_eq!(count(unbalanced), 0);
}
