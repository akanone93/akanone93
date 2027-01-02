// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bills, airtime and prepaid purchases: money sent out to an account at a biller.

use kit_contract::EntityRef;
use kit_money::Currency;
use movement::{
    Class, Fault, Movement, MovementAmountMode, MovementEndpoint, MovementEndpointKind,
    MovementQuote, MovementState, Payee, QuoteRequest, op,
};

use crate::sea::{Say, uuid};
use crate::world::{Person, World, code, key, money};

const BILL: &str = "POWER 4471-22";
const MOBILE: &str = "+999911223344";

/// Saves this account for the person and quotes a payment of this type to it.
pub(crate) async fn quote_to(
    world: &World,
    who: &Person,
    (kind, account, as_kind): (&str, &str, MovementEndpointKind),
    units: i64,
) -> Result<MovementQuote, Fault> {
    let id = kit_ids::OutsideAccountId::new(&*world.clock, &*world.random);
    let payee = Payee {
        account: account.to_owned(),
        name: "Power and light".to_owned(),
    };
    let billers = &world.outside.sea.billers;
    billers
        .lock()
        .unwrap()
        .insert(id.to_bytes(), (who.party, payee));
    let endpoint = |kind, reference: String| MovementEndpoint {
        kind,
        reference: Some(EntityRef::parse(&reference).unwrap()),
        account_id: None,
        account_code: None,
    };
    let request = QuoteRequest {
        movement_type: code(kind),
        source: endpoint(MovementEndpointKind::Wallet, who.wallet.to_string()),
        destination: endpoint(as_kind, id.to_string()),
        amount_mode: MovementAmountMode::Send,
        amount: money(units),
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
    let admitted = world
        .admitted::<op::Quote>(who, None, key(world.next()))
        .unwrap();
    let mut context = world.context();
    let answer = world.engine.quote(&mut context, &admitted, request).await;
    answer.map(|answer| answer.quote)
}

async fn paid(world: &World, who: &Person, kind: &str, account: &str) -> Movement {
    let to = (kind, account, MovementEndpointKind::Biller);
    let quote = quote_to(world, who, to, 10_000).await.unwrap();
    world
        .submit(who, &quote, key(world.next()), true)
        .await
        .unwrap()
}

async fn confirmed(world: &World, movement: &Movement) {
    let sea = &world.outside.sea;
    sea.ask_says.lock().unwrap().push_back(Say::Is(Class::Done));
    world.at("2026-03-10T09:05:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(movement), "completed");
}

/// The lines of the journal of a movement: account code, side and amount.
fn journal(world: &World, of: &Movement) -> String {
    let id = uuid(of.movement_id);
    let asked = format!(
        "SELECT string_agg(a.code || ' ' || l.side || ' ' || l.amount, ', ' \
         ORDER BY a.code, l.side) FROM ledger.journal AS j \
         JOIN ledger.line AS l ON l.journal_id = j.id \
         JOIN ledger.account AS a ON a.id = l.account_id WHERE j.movement_id = '{id}'"
    );
    world.db.ask(&asked).trim().to_owned()
}

// Verifies: MOV-020, MOV-021, MOV-110 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_bill_is_booked_to_the_billers_with_fee_and_tax() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = paid(&world, &alice, "bill_payment", BILL).await;
    assert_eq!(sent.destination.kind, MovementEndpointKind::Biller);
    confirmed(&world, &sent).await;
    assert_eq!(
        journal(&world, &sent),
        "2000 debit 10575, 2410 credit 10000, 2500.service credit 75, 4000 credit 500"
    );
}

// Verifies: MOV-021, MOV-110. The discount is fixed with the quote (I).
#[tokio::test(flavor = "multi_thread")]
async fn airtime_costs_its_amount_and_the_institution_keeps_the_discount() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let to = ("airtime_purchase", MOBILE, MovementEndpointKind::Biller);
    let unknown = quote_to(&world, &alice, to, 10_000).await;
    assert!(unknown.is_err(), "no discount is agreed");
    world.outside.discount(50_000);
    let sent = paid(&world, &alice, "airtime_purchase", MOBILE).await;
    assert_eq!(sent.total.unwrap(), money(10_000));
    // A change after the quote changes nothing that was quoted.
    world.outside.discount(90_000);
    confirmed(&world, &sent).await;
    assert_eq!(
        journal(&world, &sent),
        "2000 debit 10000, 2410 credit 9500, 4000 credit 500"
    );
    assert_eq!(world.available(alice.wallet).await, 90_000);
}

// Verifies: MOV-021. The token of a purchase is kept nowhere by the engine (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_token_of_a_prepaid_purchase_is_kept_nowhere() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    *world.outside.sea.reference.lock().unwrap() = "TOKEN-4815-1623-4200".to_owned();
    let sent = paid(&world, &alice, "prepaid_purchase", BILL).await;
    confirmed(&world, &sent).await;
    for table in [
        "movement.verdict",
        "movement.kit_outbox",
        "movement.movement",
    ] {
        let found = format!("{table} AS t WHERE t::text LIKE '%4815%'");
        assert_eq!(world.count(&found), "0", "{table}");
    }
    assert_eq!(
        world.count("movement.verdict WHERE network_ref IS NULL"),
        "1"
    );
}

// Verifies: MOV-013. What the vault answers must fit the type and the person (S).
#[tokio::test(flavor = "multi_thread")]
async fn an_account_of_another_kind_or_person_is_not_paid() {
    let world = World::new().await;
    let (alice, eve) = (world.person(100_000).await, world.person(100_000).await);
    world.outside.discount(50_000);
    let biller = MovementEndpointKind::Biller;
    for (kind, account, as_kind) in [
        ("bill_payment", MOBILE, biller),
        ("airtime_purchase", BILL, biller),
        ("bill_payment", "BANKXXAA", biller),
        ("bill_payment", BILL, MovementEndpointKind::ExternalAccount),
        ("bank_transfer_out", BILL, biller),
    ] {
        let answer = quote_to(&world, &alice, (kind, account, as_kind), 1_000).await;
        assert!(answer.is_err(), "{kind} {account}");
    }
    // A saved account of another person is none.
    let bill = ("bill_payment", BILL, biller);
    let quote = quote_to(&world, &alice, bill, 1_000).await.unwrap();
    for (owner, _) in world.outside.sea.billers.lock().unwrap().values_mut() {
        *owner = eve.party;
    }
    let refused = world
        .submit(&alice, &quote, key(world.next()), true)
        .await
        .unwrap();
    assert_eq!(refused.state, MovementState::Refused);
    assert_eq!(world.count("ledger.hold"), "0");
    let _ = Currency::parse("ETB");
}

// Verifies: MOV-110, MOV-026. Plain SQL as the role of the module changes none of this (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_role_of_the_module_writes_no_discount_and_no_exception() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    world.outside.discount(50_000);
    let to = ("airtime_purchase", MOBILE, MovementEndpointKind::Biller);
    let quote = quote_to(&world, &alice, to, 10_000).await.unwrap();
    assert_eq!(quote.movement_type.as_str(), "airtime_purchase");
    let sent = paid(&world, &alice, "bill_payment", BILL).await;
    let movement = uuid(sent.movement_id);
    let id = "(SELECT id FROM movement.quote WHERE movement_type = 'airtime_purchase')";
    let used = "(SELECT id FROM movement.quote WHERE movement_type = 'bill_payment')";
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    for (change, why) in [
        (
            format!("UPDATE movement.quote_discount SET discount = 9999 WHERE quote_id = {id}"),
            "denied",
        ),
        (
            format!("DELETE FROM movement.quote_discount WHERE quote_id = {id}"),
            "denied",
        ),
        (
            format!("SELECT movement.put_discount({used}, 5)"),
            "no discount",
        ),
        (
            format!("SELECT movement.put_discount({id}, 10000)"),
            "no discount",
        ),
        (
            format!("SELECT movement.put_discount({id}, 5)"),
            "duplicate key",
        ),
        (
            format!("INSERT INTO movement.exception (movement_id) VALUES ('{movement}')"),
            "denied",
        ),
        ("DELETE FROM movement.contradiction".to_owned(), "denied"),
    ] {
        let role = "SET ROLE movement_write";
        let written = world
            .db
            .psql("engine", &["BEGIN", cause, role, &change, "COMMIT"]);
        let refused = written.unwrap_err();
        assert!(refused.contains(why), "{change}: {refused}");
    }
}
