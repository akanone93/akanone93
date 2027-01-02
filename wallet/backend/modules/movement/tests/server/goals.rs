// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money into and out of a savings goal: only through `savings`, only between wallets of one
//! person, and never as an ordinary transfer that would pass the lock of the goal.

use kit_contract::{
    Admitted, Assurance, Call, Caller, Channel, Device, EntityRef, Hash, Module, Principal, Session,
};
use kit_ids::{CellId, Instant, WalletId};
use movement::{
    Fault, MovementAmountMode, MovementEndpoint, MovementEndpointKind, MovementError,
    MovementQuote, MovementState, QuoteRequest, op,
};
use wallets::{Place, WalletError, WalletKind, WalletPurpose};

use crate::world::{CELL, Person, World, code, etb, key, money};

const INTO: &str = "savings_contribution";
const OUT_OF: &str = "savings_withdrawal";

/// An offer asked by a module on behalf of this person, as the request layer shows it.
async fn asked(
    world: &World,
    by: Module,
    (who, seen): (&Person, Option<Channel>),
    (kind, from, to, units): (&str, WalletId, WalletId, i64),
) -> Result<MovementQuote, Fault> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let session = Session::proven(
        who.session,
        who.party,
        Hash::parse(&"ab".repeat(32)).unwrap(),
    );
    let home = CellId::parse(CELL).unwrap();
    let principal = Principal::module(home, by, by.purposes()[0]).unwrap();
    let principal = principal.for_person(session, Caller::Customer, None);
    let mut principal = principal.unwrap().on_device(Device {
        id: who.device,
        assurance: Assurance::Al3,
    });
    if let Some(channel) = seen {
        principal = principal.signed_in_at(channel);
    }
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline).with_key(key(world.next()));
    let admitted = Admitted::<op::Quote>::check(&call).unwrap();
    let request = request(kind, from, to, units);
    let answer = world
        .engine
        .quote(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.quote)
}

fn request(kind: &str, from: WalletId, to: WalletId, units: i64) -> QuoteRequest {
    let endpoint = |wallet: WalletId| MovementEndpoint {
        kind: MovementEndpointKind::Wallet,
        reference: Some(EntityRef::parse(&wallet.to_string()).unwrap()),
        account_id: None,
        account_code: None,
    };
    QuoteRequest {
        movement_type: code(kind),
        source: endpoint(from),
        destination: endpoint(to),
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
    }
}

/// The pot of a goal. The directory of the engine does not know it, as in the program.
async fn goal(world: &World, of: &Person) -> WalletId {
    let owner = of.party.to_string();
    let (kind, purpose) = (WalletKind::Pot, WalletPurpose::Goal);
    let pot = world
        .wallet_of(of.party, &owner, kind, purpose, etb())
        .await;
    world
        .outside
        .wallets
        .lock()
        .unwrap()
        .remove(&pot.to_bytes());
    pot
}

fn is(answer: &Result<MovementQuote, Fault>, wanted: &MovementError) -> bool {
    matches!(answer, Err(Fault::Refused(error)) if error == wanted)
}

// Verifies: SAV-001, SAV-003, MOV-072.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_takes_and_gives_money_only_through_savings() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_000).await, world.person(10_000).await);
    let (pot, second) = (goal(&world, &alice).await, goal(&world, &alice).await);
    let app = Some(Channel::App);
    let (savings, main) = (Module::Savings, alice.wallet);

    let offer = asked(&world, savings, (&alice, app), (INTO, main, pot, 4_000)).await;
    let offer = offer.unwrap();
    let content = offer.content.as_ref().unwrap();
    assert_eq!(content.act.as_str(), "savings_put_in");
    let paid = world.submit(&alice, &offer, key(world.next()), true).await;
    assert_eq!(paid.unwrap().state, MovementState::Completed);
    let all = (world.available(main).await, world.available(pot).await);
    assert_eq!(all, (6_000, 4_000));
    let codes = "SELECT string_agg(a.code, ',' ORDER BY a.code) FROM wallet.wallet AS w \
                 JOIN ledger.account AS a ON a.id = w.account_id WHERE w.kind = 'pot'";
    assert_eq!(world.db.ask(codes), "2010,2010");

    // Any other module, a channel without the phone, and a pass whose channel nobody knows.
    let unavailable = MovementError::TypeNotAvailable;
    let order = (OUT_OF, pot, main, 1_000);
    for (by, seen) in [
        (Module::Transfers, app),
        (savings, Some(Channel::Ussd)),
        (savings, None),
    ] {
        let refused = asked(&world, by, (&alice, seen), order).await;
        assert!(is(&refused, &unavailable), "{by:?} {seen:?} {refused:?}");
    }
    // The customer alone, without `savings`, which knows whether the goal is locked.
    let own = world.admitted::<op::Quote>(&alice, None, key(world.next()));
    let plain = request(OUT_OF, pot, main, 1_000);
    let mut ctx = world.context();
    let refused = world.engine.quote(&mut ctx, &own.unwrap(), plain).await;
    assert!(matches!(refused, Err(Fault::Refused(error)) if error == unavailable));
    // No other type reaches a goal, from either side.
    let (gives, takes) = (
        MovementError::SourceNotUsable,
        MovementError::DestinationNotUsable,
    );
    for (by, who, order, wanted) in [
        (
            Module::Transfers,
            &alice,
            ("own_transfer", pot, main, 1_000),
            &gives,
        ),
        (
            Module::Transfers,
            &alice,
            ("own_transfer", main, pot, 1_000),
            &takes,
        ),
        (
            Module::Transfers,
            &alice,
            ("p2p_transfer", pot, bob.wallet, 1_000),
            &gives,
        ),
        (
            Module::Transfers,
            &bob,
            ("p2p_transfer", bob.wallet, pot, 1_000),
            &takes,
        ),
        // Two goals, two main wallets, and the goal or the wallet of another person.
        (savings, &alice, (INTO, pot, second, 1_000), &gives),
        (savings, &alice, (INTO, main, bob.wallet, 1_000), &takes),
        (
            savings,
            &alice,
            (OUT_OF, main, main, 1_000),
            &MovementError::SameEndpoint,
        ),
        (savings, &bob, (INTO, bob.wallet, pot, 1_000), &takes),
        (savings, &bob, (OUT_OF, pot, bob.wallet, 1_000), &gives),
        (savings, &alice, (OUT_OF, pot, bob.wallet, 1_000), &takes),
    ] {
        let refused = asked(&world, by, (who, app), order).await;
        assert!(is(&refused, wanted), "{by:?} {order:?} {refused:?}");
    }
    // More than the goal holds.
    let more = asked(&world, savings, (&alice, app), (OUT_OF, pot, main, 4_001)).await;
    assert!(more.is_err());

    let offer = asked(&world, savings, (&alice, app), (OUT_OF, pot, main, 4_000)).await;
    let offer = offer.unwrap();
    assert_eq!(
        offer.content.as_ref().unwrap().act.as_str(),
        "savings_take_out"
    );
    let first = key(world.next());
    let (one, two) = tokio::join!(
        world.submit(&alice, &offer, first.clone(), true),
        world.submit(&alice, &offer, first, true),
    );
    assert_eq!(one.unwrap().movement_id, two.unwrap().movement_id);
    let all = (world.available(main).await, world.available(pot).await);
    assert_eq!(all, (10_000, 0));
}

// Verifies: SAV-001 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_itself_keeps_the_money_of_a_goal_with_its_owner() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_000).await, world.person(10_000).await);
    let pot = goal(&world, &alice).await;
    let bank = Place::Account(world.bank);
    // A taken-over engine posts what it likes; the wallets refuse it.
    let both = [alice.party, bob.party];
    let (alices, bobs, pot) = (alice.wallet, bob.wallet, Place::Wallet(pot));
    let put_in = world.posted(&both, Place::Wallet(alices), pot, 500);
    put_in.await.unwrap();
    for (from, to) in [
        (pot, Place::Wallet(bobs)),
        (Place::Wallet(bobs), pot),
        (pot, bank),
    ] {
        let refused = world.posted(&both, from, to, 500).await;
        let Err(wallets::Fault::Refused(WalletError::WalletRestricted { reason_class })) = refused
        else {
            panic!("{refused:?}");
        };
        assert_eq!(reason_class.as_str(), "own_wallets_only");
    }
    let returned = world.posted(&both, pot, Place::Wallet(alices), 500);
    returned.await.unwrap();
}
