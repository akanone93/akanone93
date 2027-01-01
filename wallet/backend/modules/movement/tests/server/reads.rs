// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface: who reads what, the pages of a list, and what is not built yet.

use kit_contract::suite::request;
use kit_contract::testing::admitted;
use kit_contract::{
    Admitted, Call, Caller, Declared, Halt, Hash, Module, Principal, Refusal, Session, Token,
};
use kit_errors::GeneralError;
use kit_ids::{CellId, Instant, MovementId};
use movement::{
    CASES, Fault, GetByReferenceRequest, GetForCaseRequest, GetRequest, ListRequest, ListResponse,
    Movement, MovementApi, MovementError, MovementFacts, MovementPayer, MovementState, op,
};

use crate::world::{CELL, Person, World, key};

async fn pair(world: &World) -> (Person, Person) {
    (world.person(50_000).await, world.person(0).await)
}

/// What a read of this person answers.
fn own<O: Declared>(world: &World, who: &Person) -> kit_contract::Admitted<O> {
    world.admitted(who, None, key(world.next())).unwrap()
}

pub(crate) async fn get(
    world: &World,
    who: &Person,
    movement: &Movement,
) -> Result<movement::GetResponse, Refusal<MovementError>> {
    let request = GetRequest {
        movement_id: movement.movement_id,
    };
    let call = own::<op::Get>(world, who);
    MovementApi::get(&world.engine, &mut world.context(), &call, request).await
}

pub(crate) async fn list(world: &World, who: &Person, request: ListRequest) -> ListResponse {
    let call = own::<op::List>(world, who);
    MovementApi::list(&world.engine, &mut world.context(), &call, request)
        .await
        .unwrap()
}

pub(crate) fn all() -> ListRequest {
    ListRequest {
        quote_id: None,
        structured_reference: None,
        network_ref: None,
        party_id: None,
        endpoint: None,
        movement_type: None,
        state: None,
        from_amount: None,
        to_amount: None,
        from: None,
        to: None,
        page_size: None,
        page_token: None,
        to_decide: false,
    }
}

pub(crate) fn general<T: core::fmt::Debug>(answer: Result<T, Refusal<MovementError>>) -> u16 {
    match answer {
        Err(Refusal::Passed(refused)) => refused.failure.code().number(),
        other => panic!("{other:?}"),
    }
}

fn number(error: GeneralError) -> u16 {
    kit_errors::Failure::from(error).code().number()
}

// Verifies: MOV-090, MOV-092 (S).
#[tokio::test(flavor = "multi_thread")]
async fn each_party_sees_its_side_and_nobody_else_sees_anything() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let eve = world.person(0).await;
    let paid = world.pay(&alice, bob.wallet, 1_000).await;

    let sender = get(&world, &alice, &paid).await.unwrap().details;
    assert_eq!(
        sender.movement.total.map(kit_money::Money::minor_units),
        Some(1_575)
    );
    assert_eq!(sender.movement.charges.len(), 2);
    let states: Vec<_> = sender.history.iter().map(|change| change.to).collect();
    assert_eq!(
        states,
        [
            MovementState::Received,
            MovementState::Checking,
            MovementState::Authorised,
            MovementState::Completed
        ]
    );

    let receiver = get(&world, &bob, &paid).await.unwrap().details.movement;
    assert_eq!((receiver.total, receiver.quote_id), (None, None));
    assert_eq!((receiver.approval_id, receiver.note_ref), (None, None));
    assert_eq!(receiver.initiator.device_id, None);
    let of_sender = |charge: &movement::MovementCharge| charge.payer == MovementPayer::Source;
    assert!(!receiver.charges.iter().any(of_sender));

    let not_found = number(GeneralError::NotFound);
    assert_eq!(general(get(&world, &eve, &paid).await), not_found);
    assert_eq!(list(&world, &eve, all()).await.movements.len(), 0);

    let request = GetByReferenceRequest {
        reference: paid.reference,
    };
    for (who, found) in [(&alice, true), (&eve, false)] {
        let call = own::<op::GetByReference>(&world, who);
        let mut context = world.context();
        let answer =
            MovementApi::get_by_reference(&world.engine, &mut context, &call, request.clone())
                .await;
        assert_eq!(answer.is_ok(), found);
    }
}

// Verifies: MOV-090 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_payment_tells_the_receiver_nothing() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    world
        .outside
        .screen
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let refused = world.submit(&alice, &quote, key(1), true).await.unwrap();
    assert_eq!(refused.state, MovementState::Refused);
    assert!(get(&world, &alice, &refused).await.is_ok());
    let not_found = number(GeneralError::NotFound);
    assert_eq!(general(get(&world, &bob, &refused).await), not_found);
    assert_eq!(list(&world, &bob, all()).await.movements.len(), 0);
}

// Verifies: MOV-092 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_list_comes_in_pages_and_takes_only_known_filters() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    for units in [100, 200, 300] {
        world.pay(&alice, bob.wallet, units).await;
    }
    for who in [&alice, &bob] {
        let mut seen = Vec::new();
        let mut token: Option<Token> = None;
        loop {
            let request = ListRequest {
                page_size: Some(2),
                page_token: token,
                ..all()
            };
            let page = list(&world, who, request).await;
            seen.extend(page.movements.iter().map(|m| m.amount.minor_units()));
            token = page.next_page_token;
            if token.is_none() {
                break;
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, [100, 200, 300]);
    }
    let filtered = ListRequest {
        from_amount: Some(crate::world::money(200)),
        to_amount: Some(crate::world::money(200)),
        ..all()
    };
    assert_eq!(list(&world, &alice, filtered).await.movements.len(), 1);

    let refused = [
        ListRequest {
            page_size: Some(101),
            ..all()
        },
        ListRequest {
            page_token: Some(Token::parse("x").unwrap()),
            ..all()
        },
        ListRequest {
            party_id: Some(bob.party),
            ..all()
        },
    ];
    for request in refused {
        let call = own::<op::List>(&world, &alice);
        let answer = MovementApi::list(&world.engine, &mut world.context(), &call, request).await;
        assert!(matches!(answer, Err(Refusal::Passed(_))), "{answer:?}");
    }
    let foreign = ListRequest {
        endpoint: Some(kit_contract::EntityRef::parse(&bob.wallet.to_string()).unwrap()),
        ..all()
    };
    let call = own::<op::List>(&world, &alice);
    let answer = MovementApi::list(&world.engine, &mut world.context(), &call, foreign).await;
    assert_eq!(general(answer), number(GeneralError::NotFound));
}

// Verifies: MOV-012, MOV-018 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_after_storing_is_never_told_as_not_carried_out() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    // The database refuses the work after the movement is stored.
    world
        .db
        .psql(
            "postgres",
            &["REVOKE EXECUTE ON FUNCTION movement.step FROM movement_write"],
        )
        .unwrap();
    let answer = world.submit(&alice, &quote, key(1), true).await;
    assert!(matches!(answer, Err(Fault::Unsettled(..))), "{answer:?}");
}

/// Every operation of a later step, asked with its sample: `FeatureDisabled`.
macro_rules! later {
    ($world:ident, $off:ident, $caller:expr, $($method:ident $op:ident $sample:literal),+) => {$(
        let call = admitted::<op::$op>($caller).expect($sample);
        let asked = request::<op::$op>(CASES, $sample).expect($sample);
        let mut context = $world.context();
        let answer = MovementApi::$method(&$world.engine, &mut context, &call, asked).await;
        let code = match answer {
            Err(Halt::Passed(refused)) => refused.failure.code().number(),
            other => panic!("{}: {other:?}", $sample),
        };
        assert_eq!(code, $off, $sample);
    )+};
}

// Fail closed: nothing of a later step is carried out.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_later_step_builds_is_off() {
    let world = World::new().await;
    let off = number(GeneralError::FeatureDisabled);
    // Of `movement.Cancel` only the initiator is built.
    later!(world, off, Caller::Staff,
        cancel Cancel "staff cancel with a reason"
    );
}

async fn facts(
    world: &World,
    by: Module,
    person: Option<&Person>,
    movement: MovementId,
) -> Result<MovementFacts, Fault> {
    let home = CellId::parse(CELL).unwrap();
    let mut principal = Principal::module(home, by, by.purposes()[0]).unwrap();
    if let Some(person) = person {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let session = Session::proven(
            person.session,
            person.party,
            Hash::parse(&"ab".repeat(32)).unwrap(),
        );
        principal = principal
            .for_person(session, Caller::Customer, None)
            .unwrap();
    }
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline);
    let admitted = Admitted::<op::GetForCase>::check(&call).unwrap();
    let wanted = GetForCaseRequest {
        movement_id: movement,
    };
    let mut ctx = world.context();
    let answer = world.engine.get_for_case(&mut ctx, &admitted, wanted);
    answer.await.map(|answer| answer.facts)
}

fn none(answer: &Result<MovementFacts, Fault>) -> bool {
    matches!(answer, Err(Fault::General(GeneralError::NotFound)))
}

// Verifies: SUP-060 (S), MOV-090 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_case_gets_the_facts_of_an_own_payment_and_of_no_other() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let carol = world.person(0).await;
    let first = world.pay(&alice, bob.wallet, 1_000).await.movement_id;
    world.at("2026-03-10T10:00:00.000Z");
    let paid = world.pay(&alice, bob.wallet, 2_000).await.movement_id;

    for who in [None, Some(&alice), Some(&bob)] {
        let found = facts(&world, Module::Support, who, paid).await.unwrap();
        assert_eq!(found.payer_party_id, Some(alice.party));
        assert_eq!(found.receiver_party_id, Some(bob.party));
        assert_eq!(found.amount.minor_units(), 2_000);
        assert_eq!(found.state, MovementState::Completed);
        assert!(found.paid_before && !found.returned && !found.money_missing);
        // Which wallet it was, support has no use for.
        assert_eq!(found.receiver_ref, None);
    }
    let found = facts(&world, Module::Trust, Some(&alice), first).await;
    let found = found.unwrap();
    assert!(!found.paid_before, "the first payment to this receiver");
    let wallet = found.receiver_ref.unwrap().to_string();
    assert_eq!(wallet, bob.wallet.to_string());
    // Somebody else's payment and none at all are answered alike.
    assert!(none(
        &facts(&world, Module::Support, Some(&carol), paid).await
    ));
    let unknown = MovementId::new(&*world.clock, &*world.random);
    assert!(none(&facts(&world, Module::Support, None, unknown).await));
}

// Verifies: SUP-071 (F), MOV-090 (S).
#[tokio::test(flavor = "multi_thread")]
async fn money_is_missing_only_while_a_hold_or_a_booking_still_stands() {
    let world = World::new().await;
    let (alice, bob) = pair(&world).await;
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let screen = &world.outside.screen;
    screen.store(1, std::sync::atomic::Ordering::SeqCst);
    let refused = world.submit(&alice, &quote, key(1), true).await.unwrap();
    screen.store(0, std::sync::atomic::Ordering::SeqCst);
    let of = |who, movement| facts(&world, Module::Support, who, movement);
    let found = of(Some(&alice), refused.movement_id).await.unwrap();
    assert_eq!(found.state, MovementState::Refused);
    assert!(!found.money_missing);
    // The receiver learns nothing of a payment that never came.
    assert!(none(&of(Some(&bob), refused.movement_id).await));

    // Sent out, refused by the network, and the hold is free in the same transaction.
    world
        .outside
        .sea
        .shut
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let sent = world.send_out(&alice, 2_000).await;
    world.at("2027-05-01T09:00:00.000Z");
    world.turn_day("2027-05-01").await;
    world.work().await;
    assert_eq!(world.state_of(&sent), "failed");
    let found = of(None, sent.movement_id).await.unwrap();
    assert_eq!(found.receiver_party_id, None, "the money was to go outside");
    assert!(!found.money_missing);
    // The same movement with a hold that nobody has freed.
    let id = crate::sea::uuid(sent.movement_id);
    let active =
        format!("UPDATE ledger.hold SET state = 'active', released = 0 WHERE movement_id = '{id}'");
    let change = [
        "BEGIN",
        "ALTER TABLE ledger.hold DISABLE TRIGGER USER",
        &active,
        "COMMIT",
    ];
    world.db.psql("postgres", &change).unwrap();
    let found = of(None, sent.movement_id).await.unwrap();
    assert!(found.money_missing);
}
