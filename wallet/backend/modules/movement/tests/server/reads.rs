// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface: who reads what, the pages of a list, and what is not built yet.

use kit_contract::suite::request;
use kit_contract::testing::admitted;
use kit_contract::{Caller, Declared, Halt, Refusal, Token};
use kit_errors::GeneralError;
use movement::{
    CASES, Fault, GetByReferenceRequest, GetRequest, ListRequest, ListResponse, Movement,
    MovementApi, MovementError, MovementPayer, MovementState, op,
};

use crate::world::{Person, World, key};

async fn pair(world: &World) -> (Person, Person) {
    (world.person(50_000).await, world.person(0).await)
}

/// What a read of this person answers.
fn own<O: Declared>(world: &World, who: &Person) -> kit_contract::Admitted<O> {
    world.admitted(who, None, key(world.next())).unwrap()
}

async fn get(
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

async fn list(world: &World, who: &Person, request: ListRequest) -> ListResponse {
    let call = own::<op::List>(world, who);
    MovementApi::list(&world.engine, &mut world.context(), &call, request)
        .await
        .unwrap()
}

fn all() -> ListRequest {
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
    }
}

fn general<T: core::fmt::Debug>(answer: Result<T, Refusal<MovementError>>) -> u16 {
    match answer {
        Err(Refusal::Passed(refused)) => refused.failure.code().number(),
        other => panic!("{other:?}"),
    }
}

fn number(error: GeneralError) -> u16 {
    kit_errors::Failure::from(error).code().number()
}

// Verifies: MOV-090, MOV-092.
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

// Verifies: MOV-090.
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

// Verifies: MOV-092.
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

// Verifies: MOV-012, MOV-018.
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
    later!(world, off, Caller::Customer,
        approve_with_pin ApproveWithPin "a transfer from a simple phone",
        cancel Cancel "a payment that was not sent yet",
        decide_approval DecideApproval "a second person approves"
    );
    later!(world, off, Caller::Staff,
        reverse Reverse "a payment is undone"
    );
    later!(world, off, Caller::System,
        put_mandate PutMandate "a standing order is taken over",
        end_mandate EndMandate "a mandate ends"
    );
}
