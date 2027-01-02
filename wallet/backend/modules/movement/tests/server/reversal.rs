// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reversals by the institution.

use crate::shops::uuid_of;
use crate::world::{CELL, Person, World, code, key};
use kit_contract::{Admitted, Call, PersonalText, Principal, Signed};
use kit_ids::{CellId, Instant, MovementId, StaffId, WalletId};
use movement::{
    Fault, MovementError, MovementProofClass, MovementRelation, MovementReversalRest,
    ReverseRequest, ReverseResponse, op,
};

pub(crate) async fn reverse(
    world: &World,
    id: MovementId,
    two: bool,
    number: u32,
    units: Option<i64>,
) -> Result<ReverseResponse, String> {
    reverse_for(world, id, two, number, units, "wrong_transfer").await
}

async fn reverse_for(
    world: &World,
    id: MovementId,
    two: bool,
    number: u32,
    units: Option<i64>,
    reason: &str,
) -> Result<ReverseResponse, String> {
    reverse_with(world, id, (two, number), units, reason, None).await
}

async fn reverse_with(
    world: &World,
    id: MovementId,
    (two, number): (bool, u32),
    units: Option<i64>,
    reason: &str,
    rest: Option<MovementReversalRest>,
) -> Result<ReverseResponse, String> {
    // One first person, so that a key sent again is a repeat.
    let first = [1, 0, 0, 0, 0, 0, 0x70, 0, 0x80, 0, 0, 0, 0, 0, 0, 1];
    let first = StaffId::from_bytes(first).map_err(|_| "staff")?;
    let staff = || StaffId::new(&*world.clock, &*world.random);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let mut signed = Signed::proven(first, [code("wallet.movement.reverse")])
        .with_reason(PersonalText::new("sent to the wrong person".to_owned()));
    if two {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let both = signed.proven_twice(staff()).unwrap();
        signed = both;
    }
    let principal = Principal::staff(CellId::parse(CELL).unwrap(), signed);
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline).with_key(key(number));
    let admitted = Admitted::<op::Reverse>::check(&call).map_err(|e| format!("{e:?}"))?;
    let request = ReverseRequest {
        movement_id: id,
        amount: units.map(crate::world::money),
        rest,
        reason_code: code(reason),
    };
    let context = &mut world.context();
    let done = world.engine.reverse(context, &admitted, request).await;
    done.map_err(|fault| match fault {
        Fault::Refused(MovementError::NotReversible { possible: None }) => {
            "not_reversible".to_owned()
        }
        Fault::Refused(MovementError::NotReversible {
            possible: Some(part),
        }) => format!("possible {}", part.minor_units()),
        other => format!("{other:?}"),
    })
}

// Verifies: MOV-042, MOV-044 (I).
#[tokio::test]
async fn two_staff_undo_a_movement_once_and_whole() {
    let world = World::new().await;
    let sender = world.person(100_000).await;
    let currency = crate::world::money(0).currency();
    let extra = wallets::WalletPurpose::Extra;
    let receiver = world.wallet_in(sender.party, extra, currency).await;
    let paid = world.pay(&sender, receiver, 5_000).await;
    assert_eq!(
        paid.total,
        Some(paid.amount),
        "the test needs a free transfer"
    );

    let alone = reverse(&world, paid.movement_id, false, 900, None).await;
    assert!(alone.is_err(), "{alone:?}");

    let undone = reverse(&world, paid.movement_id, true, 902, None).await;
    let undone = undone.unwrap().movement;
    assert_eq!(undone.parent_id, Some(paid.movement_id));
    assert_eq!(undone.relation, Some(MovementRelation::Reverses));
    assert_eq!(undone.proof_class, MovementProofClass::Staff);
    assert_eq!(world.available(sender.wallet).await, 100_000);
    assert_eq!(world.available(receiver).await, 0);
    let more = reverse(&world, paid.movement_id, true, 903, None).await;
    assert!(more.is_err(), "{more:?}");
    assert_eq!(world.available(sender.wallet).await, 100_000);
}

/// A second wallet of the same person, so that a transfer to it is free.
async fn extra(world: &World, who: &Person) -> WalletId {
    let currency = crate::world::money(0).currency();
    let purpose = wallets::WalletPurpose::Extra;
    world.wallet_in(who.party, purpose, currency).await
}

// Verifies: MOV-042 (S).
#[tokio::test]
async fn a_key_of_a_reversal_is_not_used_for_another_one() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let bob = extra(&world, &alice).await;
    let first = world.pay(&alice, bob, 5_000).await.movement_id;
    let second = world.pay(&alice, bob, 4_000).await.movement_id;
    let done = reverse(&world, first, true, 900, None).await.unwrap();
    let again = reverse(&world, first, true, 900, None).await.unwrap();
    assert_eq!(done.movement.movement_id, again.movement.movement_id);
    let why = reverse_for(&world, first, true, 900, None, "duplicate").await;
    let other = reverse(&world, second, true, 900, None).await;
    let less = reverse(&world, first, true, 900, Some(1_000)).await;
    for reused in [why, other, less] {
        let answer = reused.unwrap_err();
        assert!(answer.contains("KeyReused"), "{answer}");
    }
    assert_eq!(world.available(bob).await, 4_000);
}

// Verifies: MOV-043, MOV-044 (I, S).
#[tokio::test]
async fn what_the_receiver_has_goes_back_and_the_rest_is_claimed_once() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let bob = extra(&world, &alice).await;
    let third = extra(&world, &alice).await;
    let paid = world.pay(&alice, bob, 5_000).await.movement_id;
    let receiver = Person {
        wallet: bob,
        ..alice.clone()
    };
    world.pay(&receiver, third, 3_000).await;
    let claim = Some(MovementReversalRest::Claim);
    // Nothing is left of this one: no movement over nothing, and no claim begins.
    let gone = world.pay(&receiver, third, 500).await.movement_id;
    world
        .pay(
            &Person {
                wallet: third,
                ..alice.clone()
            },
            alice.wallet,
            3_500,
        )
        .await;
    let none = reverse_with(&world, gone, (true, 899), None, "wrong_transfer", claim).await;
    assert_eq!(none.unwrap_err(), "possible 0");
    let ask = |number, units, rest| {
        reverse_with(&world, paid, (true, number), units, "wrong_transfer", rest)
    };
    let block = Some(MovementReversalRest::Block);
    assert_eq!(ask(900, None, block).await.unwrap_err(), "not_reversible");
    assert_eq!(ask(901, None, None).await.unwrap_err(), "possible 1500");
    let done = ask(902, Some(4_000), claim).await.unwrap().movement;
    assert_eq!(done.amount.minor_units(), 1_500);
    assert_eq!(world.available(bob).await, 0);
    let again = ask(902, Some(4_000), claim).await.unwrap().movement;
    assert_eq!(again.movement_id, done.movement_id);
    for (units, rest) in [(Some(1_500), claim), (Some(4_000), None)] {
        let other = ask(902, units, rest).await.unwrap_err();
        assert!(other.contains("KeyReused"), "{other}");
    }
    let claims = "SELECT amount FROM movement.reversal_claim";
    let kept = by_hand(&world, false, &[claims]).unwrap();
    assert_eq!(kept.lines().last(), Some("2500"));
    let told = "SELECT count(*) FROM movement.kit_outbox WHERE data::text LIKE '%\"claim\"%2500%'";
    assert_eq!(world.db.psql("postgres", &[told]).unwrap().trim(), "1");
    // There is one claim for a payment, and it does not grow.
    assert_eq!(ask(903, None, claim).await.unwrap_err(), "possible 0");
    world.pay(&alice, bob, 1_000).await;
    assert_eq!(ask(904, None, claim).await.unwrap_err(), "not_reversible");
    assert_eq!(world.available(bob).await, 1_000);
    let reversal = uuid_of(done.movement_id);
    let late = format!(
        "INSERT INTO movement.reversal_claim (movement_id, original_id, amount) \
         SELECT movement_id, '{}', 1 FROM movement.reversal WHERE movement_id = '{reversal}'",
        uuid_of(paid)
    );
    refused(
        by_hand(&world, true, &[&late]),
        "not the rest of a reversal",
    );
}

/// Statements in one transaction with a cause, as the role of the module or as the owner.
pub(crate) fn by_hand(world: &World, role: bool, statements: &[&str]) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let mut all = vec!["BEGIN", cause];
    if role {
        all.push("SET LOCAL ROLE movement_write");
    }
    all.extend_from_slice(statements);
    all.push("COMMIT");
    world
        .db
        .psql(if role { "engine" } else { "postgres" }, &all)
}

/// The call of `put_reversal` for a new movement of this ID.
fn put(world: &World, id: &str, original: &str, second: &str) -> String {
    let reference = kit_ids::MovementReference::new(&*world.random);
    format!(
        "SELECT movement.put_reversal('{id}', '{reference}', '{original}', 'staff:a', \
         gen_random_uuid(), 'a', '{second}', 'wrong_transfer', 1, 5000, 0)"
    )
}

/// A quote and a movement of the type, written as the mirror of `original` with one column of
/// both changed.
fn mirror(id: &str, original: &str, column: &str, value: &str) -> String {
    let changes = format!(
        "jsonb_build_object('movement_type', 'reversal', 'source', m.destination, \
         'destination', m.source, 'party', m.destination_party, 'destination_party', m.party, \
         'amount', m.received, 'received', m.total, 'total', m.received) \
         || jsonb_build_object('{column}', {value}, 'cause_id', NULL)"
    );
    format!(
        "WITH c AS (SELECT {changes} AS v, m.id AS of FROM movement.movement AS m \
             WHERE m.id = '{original}'), \
         q AS (INSERT INTO movement.quote SELECT (jsonb_populate_record(q, \
             c.v || jsonb_build_object('id', '{id}'))).* \
             FROM c JOIN movement.movement AS m ON m.id = c.of \
             JOIN movement.quote AS q ON q.id = m.quote_id RETURNING id) \
         INSERT INTO movement.movement SELECT (jsonb_populate_record(m, c.v || \
             jsonb_build_object('id', q.id, 'quote_id', q.id, 'state', 'received', \
             'final_ms', NULL, 'idempotency_key', gen_random_uuid(), \
             'reference', reverse(m.reference)))).* \
         FROM c JOIN movement.movement AS m ON m.id = c.of, q"
    )
}

fn refused(answer: Result<String, String>, with: &str) {
    let message = answer.unwrap_err();
    assert!(message.contains(with), "{with}: {message}");
}

// Verifies: MOV-042, MOV-044 (S).
#[tokio::test]
async fn plain_sql_of_the_module_makes_no_reversal() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let bob = extra(&world, &alice).await;
    let paid_id = world.pay(&alice, bob, 5_000).await.movement_id;
    let paid = uuid_of(paid_id);
    let new = "00000000-0000-4000-8000-000000000001";

    let row = format!(
        "INSERT INTO movement.reversal (movement_id, quote_id, original_id, staff, second_staff, \
         reason_code, part) VALUES ('{new}', '{new}', '{paid}', 'a', 'b', 'x', false)"
    );
    refused(by_hand(&world, true, &[&row]), "permission denied");
    let without = mirror(new, &paid, "device", "'staff'");
    refused(by_hand(&world, true, &[&without]), "permission denied");
    refused(by_hand(&world, false, &[&without]), "not the mirror");
    let alone = put(&world, new, &paid, "a");
    refused(by_hand(&world, true, &[&alone]), "reversal_two_staff");

    // With a row of two staff, as only the owner can write it alone, each other content fails.
    for (column, value) in [
        ("amount", "4999, 'total', 4999, 'received', 4999"),
        ("party", "'pty_' || repeat('0', 25) || '1'"),
        ("destination", "gen_random_uuid()"),
        ("currency", "'USD'"),
    ] {
        let forged = mirror(new, &paid, column, value);
        refused(by_hand(&world, false, &[&row, &forged]), "not the mirror");
    }

    let stored = put(&world, new, &paid, "b");
    refused(by_hand(&world, true, &[&stored]), "without its booking");
    let steps = [
        ("received", "checking"),
        ("checking", "authorised"),
        ("authorised", "completed"),
    ]
    .map(|(from, to)| format!("SELECT movement.step('{new}', '{from}', '{to}', NULL, 1)"));
    let ended = [&stored, &steps[0], &steps[1], &steps[2]].map(String::as_str);
    refused(by_hand(&world, true, &ended), "without its booking");
    // A part without a journal of its own.
    let part = stored.replace("5000, 0)", "1000, 0)");
    let ended = [&part, &steps[0], &steps[1], &steps[2]].map(String::as_str);
    refused(by_hand(&world, true, &ended), "without its booking");

    let given = format!(
        "INSERT INTO movement.given_back (original_id, currency, got, given) \
         VALUES ('{paid}', 'ETB', 5000, 1)"
    );
    let after = put(&world, new, &paid, "b");
    let answer = by_hand(
        &world,
        false,
        &[&given, "SET LOCAL ROLE movement_write", &after],
    );
    refused(answer, "given_back_within");

    // Once reversed, and before it is completed, `put_reversal` stores nothing.
    reverse(&world, paid_id, true, 900, None).await.unwrap();
    world.engine.stop_at(1);
    let quote = world.quote(&alice, bob, 3_000).await.unwrap();
    let stopped = world.submit(&alice, &quote, key(901), true).await;
    world.engine.stop_at(0);
    assert!(stopped.is_err(), "{stopped:?}");
    let open = world
        .db
        .ask("SELECT id FROM movement.movement WHERE state <> 'completed'");
    for original in [paid.as_str(), open.trim()] {
        let second = put(&world, new, original, "b");
        by_hand(&world, true, &[&second]).unwrap();
    }
    assert_eq!(world.count("movement.reversal"), "1");
}

pub(crate) fn linked(world: &World) -> String {
    world
        .db
        .ask("SELECT count(*) FROM movement.kit_outbox WHERE kind = 'movement.linked.v1'")
}

// Verifies: MOV-042, MOV-043, MOV-044 (I).
#[tokio::test]
async fn parts_add_up_to_no_more_than_the_receiver_got() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let bob = extra(&world, &alice).await;
    let paid = world.pay(&alice, bob, 5_000).await.movement_id;
    let part = reverse(&world, paid, true, 910, Some(1_000)).await.unwrap();
    assert_eq!(part.rest, Some(crate::world::money(4_000)));
    assert_eq!(part.movement.parent_id, Some(paid));
    let again = reverse(&world, paid, true, 910, Some(1_000)).await.unwrap();
    assert_eq!(part.movement.movement_id, again.movement.movement_id);
    reverse(&world, paid, true, 911, Some(1_500)).await.unwrap();
    assert_eq!(world.available(bob).await, 2_500);
    for units in [2_501, 5_000] {
        let above = reverse(&world, paid, true, 912, Some(units)).await;
        let answer = above.unwrap_err();
        assert!(answer.contains("REFUND_EXCEEDS_PAYMENT"), "{answer}");
    }
    // All that is left, after a part: a journal of its own, not the mirror.
    let rest = reverse(&world, paid, true, 913, None).await.unwrap();
    assert_eq!(rest.movement.amount, crate::world::money(2_500));
    assert_eq!(rest.rest, None);
    assert_eq!(world.available(alice.wallet).await, 100_000);
    assert_eq!(world.available(bob).await, 0);
    assert_eq!(linked(&world), "3");
    let above = format!(
        "UPDATE movement.given_back SET given = given + 1 WHERE original_id = '{}'",
        uuid_of(paid)
    );
    refused(by_hand(&world, true, &[&above]), "permission denied");
    refused(by_hand(&world, false, &[&above]), "given_back_within");
}

// Verifies: MOV-043 (I).
#[tokio::test]
async fn money_that_is_gone_is_named_with_the_possible_part() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let bob = extra(&world, &alice).await;
    let other = extra(&world, &alice).await;
    let paid = world.pay(&alice, bob, 5_000).await.movement_id;
    let holder = Person {
        wallet: bob,
        ..alice.clone()
    };
    world.pay(&holder, other, 3_800).await;
    let answer = reverse(&world, paid, true, 920, None).await.unwrap_err();
    assert_eq!(answer, "possible 1200");
    assert_eq!(world.available(bob).await, 1_200);
    let part = reverse(&world, paid, true, 921, Some(1_200)).await.unwrap();
    assert_eq!(part.rest, Some(crate::world::money(3_800)));
}

// Verifies: MOV-043, MOV-044, PRL-006 (I).
#[tokio::test]
async fn charges_that_go_back_completely_go_with_the_first_part() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let carol = world.person(0).await;
    let paid = world.pay(&alice, carol.wallet, 5_000).await;
    let charges = 100_000 - 5_000 - world.available(alice.wallet).await;
    assert!(charges > 0, "a transfer to another person has a fee");
    let id = paid.movement_id;
    let first = reverse(&world, id, true, 930, Some(2_000)).await.unwrap();
    assert_eq!(
        first.movement.received,
        crate::world::money(2_000 + charges)
    );
    let rest = reverse(&world, id, true, 931, None).await.unwrap();
    assert_eq!(rest.movement.received, crate::world::money(3_000));
    assert_eq!(world.available(alice.wallet).await, 100_000);
    assert_eq!(world.available(carol.wallet).await, 0);
    // A whole reversal of a movement with charges is the mirror.
    let again = world.pay(&alice, carol.wallet, 5_000).await.movement_id;
    reverse(&world, again, true, 932, None).await.unwrap();
    assert_eq!(world.available(alice.wallet).await, 100_000);
}
