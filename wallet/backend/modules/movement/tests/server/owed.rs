// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What cannot be refused: clearings, credits of disputes, chargebacks and the recovery of
//! what is owed.

use std::sync::Arc;

use kit_contract::{Base64, EntityRef, Module};
use kit_ids::{MerchantId, MovementId, WalletId};
use movement::{
    Fault, Movement, MovementEndpoint, MovementEndpointKind, MovementError, MovementProof,
    MovementRelation, MovementRule, MovementRuleInput, MovementState, QuoteRequest, SubmitRequest,
    op,
};

use crate::mandates::module;
use crate::receiving::Door;
use crate::shops::{Bench, endpoint};
use crate::world::{Person, World, code, etb, money};

pub(crate) fn own(account: &str) -> MovementEndpoint {
    MovementEndpoint {
        kind: MovementEndpointKind::System,
        reference: None,
        account_id: None,
        account_code: Some(code(account)),
    }
}

pub(crate) fn at(wallet: WalletId) -> MovementEndpoint {
    endpoint(MovementEndpointKind::Wallet, Some(wallet.to_string()))
}

pub(crate) fn shop(merchant: MerchantId) -> MovementEndpoint {
    endpoint(MovementEndpointKind::Merchant, Some(merchant.to_string()))
}

pub(crate) fn asked(
    kind: &str,
    (source, destination): (MovementEndpoint, MovementEndpoint),
    units: i64,
    parent: Option<MovementId>,
) -> QuoteRequest {
    let relation = match kind {
        "chargeback" => Some(MovementRelation::ChargesBack),
        "dispute_credit" | "dispute_credit_back" => Some(MovementRelation::Corrects),
        _ => None,
    };
    QuoteRequest {
        movement_type: code(kind),
        source,
        destination,
        amount_mode: movement::MovementAmountMode::Send,
        amount: money(units),
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        service_step: false,
        parent_id: parent,
        relation,
        mandate: None,
        counter: None,
        counter_receiver: None,
    }
}

pub(crate) fn rule(kind: &str) -> MovementProof {
    MovementProof::Rule(MovementRule {
        code: code(kind),
        version: 1,
        inputs: vec![MovementRuleInput {
            key: code("case"),
            value: code("1"),
        }],
    })
}

pub(crate) fn stated(reference: &str, kind: &str, units: i64) -> MovementProof {
    let kind = kind.replace('_', "+");
    let text = format!("stated/processor/{reference}/{kind}/{units}/");
    // The letters of a statement here are those of base64, in fours.
    let text = format!("{text}{}", "x".repeat((4 - text.len() % 4) % 4));
    MovementProof::Statement(Base64::parse(&text).unwrap())
}

/// The proof of the class of this type, with a new reference.
pub(crate) fn proof(world: &World, kind: &str, units: i64) -> MovementProof {
    if matches!(kind, "card_payment" | "chargeback") {
        stated(&format!("ref{}", world.next()), kind, units)
    } else {
        rule(kind)
    }
}

/// Shops, the accounts of a card scheme, and a connector whose statements are read.
pub(crate) async fn carded() -> Bench {
    let mut bench = Bench::refunding().await;
    bench.world.open_account("1110").await;
    bench.world.engine = bench
        .world
        .engine
        .clone()
        .with_arrivals(Arc::new(Door::default()));
    bench
}

pub(crate) async fn drawn(
    world: &World,
    by: Module,
    request: QuoteRequest,
) -> Result<movement::MovementQuote, Fault> {
    let admitted = module::<op::Quote>(world, by, None);
    let context = &mut world.context();
    Ok(world.engine.quote(context, &admitted, request).await?.quote)
}

pub(crate) async fn started(
    world: &World,
    by: Module,
    request: QuoteRequest,
) -> Result<Movement, Fault> {
    let quote = drawn(world, by, request).await?;
    let kind = quote.movement_type.as_str().to_owned();
    let proof = proof(world, &kind, quote.amount.minor_units());
    let submit = SubmitRequest {
        quote_id: quote.quote_id,
        proofs: vec![proof],
        confirm_duplicate: false,
        note_ref: None,
    };
    let admitted = module::<op::Submit>(world, by, None);
    let context = &mut world.context();
    Ok(world
        .engine
        .submit(context, &admitted, submit)
        .await?
        .movement)
}

pub(crate) async fn cleared(world: &World, who: &Person, units: i64) -> Result<Movement, Fault> {
    let ends = (at(who.wallet), own("1110"));
    started(
        world,
        Module::Cards,
        asked("card_payment", ends, units, None),
    )
    .await
}

/// What is booked on the accounts of this code of an owner, on their normal side.
pub(crate) fn stands(world: &World, account: &str, owner: &str) -> i64 {
    let question = format!(
        "SELECT coalesce(sum(CASE WHEN l.side = a.normal_side THEN l.amount ELSE -l.amount END), 0) \
         FROM ledger.account AS a JOIN ledger.line AS l ON l.account_id = a.id \
         WHERE a.code = '{account}' AND a.owner_ref = '{owner}'"
    );
    world.db.ask(&question).trim().parse().unwrap()
}

/// Every journal is whole, every movement of these types has one, and nobody is below zero.
pub(crate) fn sound(world: &World) {
    let checks = [
        "SELECT count(*) FROM (SELECT FROM ledger.line GROUP BY journal_id \
         HAVING sum(CASE WHEN side = 'debit' THEN amount ELSE -amount END) <> 0) AS x",
        "SELECT count(*) FROM movement.movement AS m WHERE movement.is_owed(m.movement_type) \
         AND (m.state <> 'completed' OR (SELECT count(*) FROM ledger.journal AS j \
         WHERE j.movement_id = m.id) <> 1)",
        "SELECT count(*) FROM ledger.account AS a CROSS JOIN LATERAL ledger.balance_now(a.id) \
         AS b WHERE a.code IN ('2000', '2200', '2210', '2220', '1320', '1330') AND b.available < 0",
        "SELECT count(*) FROM movement.movement AS m WHERE movement.is_owed(m.movement_type) \
         AND NOT EXISTS (SELECT FROM movement.transition AS t WHERE t.movement_id = m.id \
         AND t.to_state = 'completed')",
        // One event for the end, and one for the original it belongs to.
        "SELECT (SELECT count(*) FROM movement.kit_outbox) - (SELECT count(*) + count(*) FILTER \
         (WHERE movement_type IN ('chargeback', 'dispute_credit', 'dispute_credit_back')) \
         FROM movement.movement WHERE state = 'completed')",
    ];
    for check in checks {
        assert_eq!(world.db.ask(check).trim(), "0", "{check}");
    }
}

async fn merchant_account(world: &World, merchant: MerchantId, account: &str, units: i64) {
    let request = ledger::OpenAccountRequest {
        code: code(account),
        currency: etb(),
        owner_ref: Some(EntityRef::parse(&merchant.to_string()).unwrap()),
        policy: None,
        overdraft_limit: None,
        busy: false,
    };
    let mut context = world.context();
    let cause = kit_db::Cause::operation("settlement.Test");
    let opened = context.transaction(cause, async |tx| {
        world.ledger.open_account(tx, &request).await
    });
    let account = opened.await.unwrap().account.id;
    if units > 0 {
        world.book(account, units).await;
    }
}

pub(crate) async fn merchant_with(
    bench: &Bench,
    (unsettled, reserve, wallet): (i64, i64, i64),
) -> (MerchantId, Person, Person, MovementId) {
    let world = &bench.world;
    let payer = world.person(1_000_000).await;
    let (id, owner) = bench.merchant().await;
    let paid = bench
        .send(&payer, Bench::payment(&payer, id, 200_000))
        .await;
    let paid = paid.unwrap().movement_id;
    // What the payment has brought leaves again, so that the wallet holds what is asked.
    let left = world.available(owner.wallet).await;
    let away = world.person(0).await;
    world
        .pay_out(owner.wallet, away.wallet, left - wallet)
        .await;
    merchant_account(world, id, "2210", unsettled).await;
    merchant_account(world, id, "2220", reserve).await;
    (id, owner, payer, paid)
}

// Verifies: MOV-103 (I). Example: MOV-103/a (I).
#[tokio::test]
async fn a_clearing_takes_what_is_there_and_the_rest_is_owed() {
    let bench = carded().await;
    let world = &bench.world;
    let (alice, bob) = (world.person(5_000).await, world.person(0).await);
    let done = cleared(world, &alice, 8_000).await.unwrap();
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(world.available(alice.wallet).await, 0);
    let owner = alice.party.to_string();
    assert_eq!(stands(world, "1320", &owner), 3_000);
    let event = world.db.ask(&format!(
        "SELECT (data::jsonb ->> 'shortfall') || ' ' || (data::jsonb ->> 'amount') \
         FROM movement.kit_outbox WHERE subject = '{}'",
        done.movement_id
    ));
    assert!(event.contains("3000") && event.contains("8000"), "{event}");
    // Enough money leaves no debt, and no other type may leave one.
    world.fund(alice.wallet, 9_000).await;
    cleared(world, &alice, 9_000).await.unwrap();
    assert_eq!(stands(world, "1320", &owner), 3_000);
    let refused = world.quote(&alice, bob.wallet, 1).await;
    assert!(matches!(refused, Err(Fault::Wallet(_))), "{refused:?}");
    sound(world);
}

// Verifies: MOV-104 (I).
#[tokio::test]
async fn a_debt_is_recovered_once_and_never_below_zero() {
    let bench = carded().await;
    let world = &bench.world;
    let alice = world.person(0).await;
    let owner = alice.party.to_string();
    let recover = |units| {
        let ends = (at(alice.wallet), own("1320"));
        asked("debt_recovery", ends, units, None)
    };
    let none = |answer: Result<Movement, Fault>| {
        assert!(
            matches!(
                answer,
                Err(Fault::Refused(MovementError::AmountOutOfRange { .. }))
            ),
            "{answer:?}"
        );
    };
    none(started(world, Module::Cards, recover(100)).await);
    cleared(world, &alice, 3_000).await.unwrap();
    // Nothing is there yet.
    none(started(world, Module::Cards, recover(3_000)).await);
    world.fund(alice.wallet, 1_000).await;
    let first = started(world, Module::Cards, recover(3_000)).await.unwrap();
    assert_eq!(first.amount, money(1_000));
    assert_eq!(world.available(alice.wallet).await, 0);
    assert_eq!(stands(world, "1320", &owner), 2_000);

    // Two quotes for the same debt at the same time: one takes it.
    world.fund(alice.wallet, 10_000).await;
    let (one, two) = tokio::join!(
        started(world, Module::Cards, recover(2_000)),
        started(world, Module::Settlement, recover(2_000))
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    assert_eq!(stands(world, "1320", &owner), 0);
    assert_eq!(world.available(alice.wallet).await, 8_000);
    none(started(world, Module::Cards, recover(1)).await);
    sound(world);
}

// Verifies: STL-014 (I). Example: STL-014/a (I).
#[tokio::test]
async fn a_chargeback_takes_the_money_of_a_merchant_in_its_order() {
    let bench = carded().await;
    let world = &bench.world;
    let (id, owner, payer, paid) = merchant_with(&bench, (50_000, 30_000, 20_000)).await;
    let name = id.to_string();
    let back = |units, to| asked("chargeback", (shop(id), to), units, Some(paid));
    let left = async || {
        let unsettled = (stands(world, "2210", &name), stands(world, "2220", &name));
        (
            unsettled.0,
            unsettled.1,
            world.available(owner.wallet).await,
            stands(world, "1320", &name),
        )
    };
    let cards = Module::Cards;
    started(world, cards, back(40_000, own("1110")))
        .await
        .unwrap();
    assert_eq!(left().await, (10_000, 30_000, 20_000, 0));
    let last = started(world, cards, back(95_000, own("1110"))).await;
    let last = last.unwrap();
    assert_eq!(left().await, (0, 0, 0, 35_000));
    assert_eq!(last.relation, Some(MovementRelation::ChargesBack));
    assert_eq!(last.parent_id, Some(paid));
    assert_eq!(last.source, shop(id));
    // The money may also go back to the payer here, and never more than was paid.
    let before = world.available(payer.wallet).await;
    let more = started(world, cards, back(65_001, at(payer.wallet))).await;
    assert!(matches!(
        more,
        Err(Fault::Refused(MovementError::NotReversible { .. }))
    ));
    started(world, cards, back(65_000, at(payer.wallet)))
        .await
        .unwrap();
    assert_eq!(world.available(payer.wallet).await, before + 65_000);
    assert_eq!(left().await, (0, 0, 0, 100_000));
    // A merchant pays its debt from money that is not settled.
    let currency = "2210";
    world.credit_owner(currency, &name, 70_000).await;
    let request = asked("debt_recovery", (shop(id), own("1320")), 100_000, None);
    let paid_back = started(world, Module::Settlement, request).await.unwrap();
    assert_eq!(paid_back.amount, money(70_000));
    assert_eq!(left().await, (0, 0, 0, 30_000));
    sound(world);
}

// Verifies: MOV-103 (I).
#[tokio::test]
async fn a_credit_of_a_dispute_goes_back_and_a_won_dispute_ends_it() {
    let bench = carded().await;
    let world = &bench.world;
    let alice = world.person(10_000).await;
    let (cards, owner) = (Module::Cards, alice.party.to_string());
    let (one, two) = (
        cleared(world, &alice, 4_000).await.unwrap().movement_id,
        cleared(world, &alice, 6_000).await.unwrap().movement_id,
    );
    let credit = |units, of| {
        let ends = (own("1330"), at(alice.wallet));
        asked("dispute_credit", ends, units, Some(of))
    };
    let lost = started(world, cards, credit(4_000, one)).await.unwrap();
    let won = started(world, cards, credit(6_000, two)).await.unwrap();
    assert_eq!(stands(world, "1330", &owner), 10_000);
    // A payment is credited once.
    assert!(started(world, cards, credit(1, two)).await.is_err());

    // Lost: the holder has spent most of it, so the rest is owed.
    let bob = world.person(0).await;
    world.pay_out(alice.wallet, bob.wallet, 9_000).await;
    let ends = || (at(alice.wallet), own("1330"));
    let back = |units, of| asked("dispute_credit_back", ends(), units, Some(of));
    started(world, cards, back(4_000, lost.movement_id))
        .await
        .unwrap();
    assert_eq!(world.available(alice.wallet).await, 0);
    assert_eq!(stands(world, "1320", &owner), 3_000);
    assert_eq!(stands(world, "1330", &owner), 6_000);
    let again = started(world, cards, back(4_000, lost.movement_id)).await;
    assert!(again.is_err());

    // Won: the money of the scheme ends the credit, and the wallet does not move.
    let ends = || (own("1110"), own("1330"));
    let request = || asked("chargeback", ends(), 6_000, Some(won.movement_id));
    started(world, cards, request()).await.unwrap();
    assert_eq!(world.available(alice.wallet).await, 0);
    assert_eq!(stands(world, "1330", &owner), 0);
    assert!(started(world, cards, request()).await.is_err());

    // Without a credit the holder is paid.
    let third = cleared(world, &alice, 500).await.unwrap().movement_id;
    let ends = (own("1110"), at(alice.wallet));
    started(world, cards, asked("chargeback", ends, 500, Some(third)))
        .await
        .unwrap();
    assert_eq!(world.available(alice.wallet).await, 500);
    sound(world);
}
