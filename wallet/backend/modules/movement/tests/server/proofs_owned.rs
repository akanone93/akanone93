// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that comes in, mandates and services that wait: what the engine owes to the parts
//! around it.

use std::sync::atomic::Ordering;

use kit_contract::{Admitted, Call, Module, Principal, Wire};
use kit_ids::{CellId, Instant, MandateId};
use movement::{MovementMandateState, MovementResult, MovementState, Named, op};
use wallets::WalletRestrictionSide;

use crate::cancel::cancel;
use crate::mandates::{Asked, end, mandate, not_valid, pay, put, quote};
use crate::proofs::get;
use crate::receiving::{report, setting, statement};
use crate::refusals::restrict;
use crate::services::shop;
use crate::world::{CELL, Person, World, key};

/// Opens a cause as the role of the module and runs these statements.
pub(crate) fn by_hand(world: &World, changes: &[&str]) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let mut all = vec!["BEGIN", cause, "SET ROLE movement_write"];
    all.extend_from_slice(changes);
    all.push("COMMIT");
    world.db.psql("engine", &all)
}

// Verifies: MOV-032 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_network_that_takes_money_back_is_told_no_and_another_leaves_it_in_suspense() {
    let (world, _, engine, door, _) = setting().await;
    let named = |of: &Person, closed| {
        let number = world.wallet_number(of.wallet);
        let wallet = of.wallet;
        let mut numbers = door.numbers.lock().unwrap();
        numbers.insert(number.clone(), Named { wallet, closed });
        number
    };
    let (gone, shut, full) = (
        world.person(0).await,
        world.person(0).await,
        world.person(0).await,
    );
    let (gone_nr, shut_nr, full_nr) =
        (named(&gone, true), named(&shut, false), named(&full, false));
    restrict(&world, shut.wallet, WalletRestrictionSide::Incoming).await;
    let suspense = || {
        world.number(
            "SELECT coalesce(sum(e.amount), 0) FROM ledger.line AS e JOIN ledger.account AS a \
             ON a.id = e.account_id WHERE a.code = '2900' AND e.side = 'credit'",
        )
    };
    let mut kept = 0;
    for (nth, (number, units, why)) in [
        ("000000".to_owned(), 500, "receiver"),
        (gone_nr, 600, "closed"),
        (shut_nr, 700, "blocked"),
        (full_nr, 200_000, "limit"),
    ]
    .into_iter()
    .enumerate()
    {
        let of_network = |reference: &str, rule: &str| {
            let said = statement(reference, "instant_in", units, &number);
            said.replace("/keep", &format!("/{rule}"))
        };
        // The rules of this network allow a refusal: nothing is booked.
        let refusable = of_network(&format!("r{nth}"), "reject");
        let told = report(&world, &engine, &refusable).await.unwrap().standing;
        assert_eq!(told.state, MovementState::Refused, "{why}");
        assert!(told.reason.is_some(), "{why}");
        assert_eq!(suspense(), kept, "{why}");
        let cases = door.cases.lock().unwrap().len();
        // This network does not: the money is in the account of what is not clear, once, and
        // somebody has to look at it.
        let last = of_network(&format!("k{nth}"), "keep");
        for _ in 0..2 {
            let told = report(&world, &engine, &last).await.unwrap().standing;
            assert_eq!(told.state, MovementState::Held, "{why}");
        }
        kept += units;
        assert_eq!(suspense(), kept, "{why}");
        let opened = door.cases.lock().unwrap()[cases..].to_vec();
        assert_eq!(opened, [why]);
    }
    for person in [&gone, &shut, &full] {
        assert_eq!(world.available(person.wallet).await, 0);
    }
}

// Verifies: MOV-034 (S).
#[tokio::test(flavor = "multi_thread")]
async fn no_caller_books_money_in_without_the_statement_of_its_own_connector() {
    let (world, alice, engine, door, number) = setting().await;
    // A module, whichever it is, has no way to the operation at all.
    let here = CellId::parse(CELL).unwrap();
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    for name in [Module::Transfers, Module::Payments, Module::Settlement] {
        let principal = Principal::module(here, name, name.purposes()[0]).unwrap();
        let asked = Call::new(principal, deadline).with_key(key(world.next()));
        assert!(Admitted::<op::ReceivePayment>::check(&asked).is_err());
    }
    // A connector without a statement, with the one of another, and with changed members.
    let good = statement("s1", "instant_in", 5_000_000, &number);
    for forged in [
        good.replace("signed", "forged"),
        good.replace("switch", "other"),
        good.replace("instant+in", "p2p+transfer"),
        good.replace("5000000", "0"),
        "signed".to_owned(),
    ] {
        let answer = report(&world, &engine, &forged).await;
        assert!(answer.is_err(), "{forged}: {answer:?}");
    }
    // An engine without connectors believes nobody.
    assert!(report(&world, &world.engine, &good).await.is_err());
    // Nor does the database, whatever the role of the module writes.
    let movement = "INSERT INTO movement.incoming SELECT * FROM movement.incoming";
    assert!(by_hand(&world, &[movement]).unwrap_err().contains("denied"));
    assert_eq!(world.count("movement.movement"), "0");
    assert_eq!(world.count("movement.incoming"), "0");
    assert_eq!(world.available(alice.wallet).await, 1_000);
    assert!(door.cases.lock().unwrap().is_empty());
}

fn told(world: &World, id: MandateId) -> String {
    world.db.ask(&format!(
        "SELECT coalesce(string_agg(data::jsonb ->> 'state', ' ' ORDER BY sequence), '') \
         FROM movement.kit_outbox WHERE subject = '{id}'"
    ))
}

const ACTIVE: &str = "MOVEMENT_MANDATE_STATE_ACTIVE";
const ENDED: &str = "MOVEMENT_MANDATE_STATE_ENDED";

// Verifies: MOV-055 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_a_new_mandate_that_ends_the_former_when_the_guard_has_it() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let former = mandate(&world, &alice, &bob, 2_000).await;
    let next = |replaces, most| Asked {
        id: MandateId::new(&*world.clock, &*world.random),
        payer: &alice,
        to: &bob,
        most,
        confirmed: most,
        replaces,
    };
    let of = |id| {
        let bytes = MandateId::to_bytes(id);
        let hex = bytes.iter().map(|byte| format!("{byte:02x}"));
        world.db.ask(&format!(
            "SELECT state FROM movement.mandate WHERE id = '{}'",
            hex.collect::<String>()
        ))
    };
    // While the guard does not have the new one, the former one stays and pays.
    world.outside.guard_down.store(true, Ordering::SeqCst);
    let larger = next(Some(former), 9_000);
    let id = larger.id;
    let waiting = put(&world, larger).await.unwrap();
    assert_eq!(waiting.state, MovementMandateState::Waiting);
    assert_eq!((of(id).trim(), of(former).trim()), ("waiting", "active"));
    let one = quote(&world, (former, 1), (&alice, &bob), 100).await;
    let paid = pay(&world, (former, 1), &one.unwrap()).await.unwrap();
    assert_eq!(paid.state, MovementState::Completed);
    world.outside.guard_down.store(false, Ordering::SeqCst);
    let again = Asked {
        id,
        ..next(Some(former), 9_000)
    };
    let active = put(&world, again).await.unwrap();
    assert_eq!(active.state, MovementMandateState::Active);
    assert_eq!((of(id).trim(), of(former).trim()), ("active", "ended"));
    assert_eq!(told(&world, former), format!("{ACTIVE} {ENDED}"));
    assert_eq!(told(&world, id), ACTIVE);
    let old = quote(&world, (former, 2), (&alice, &bob), 100).await;
    assert!(not_valid(&old));
    // The ended one, one that never was, and one of another person are not replaced.
    let carol = world.person(1_000).await;
    let theirs = mandate(&world, &carol, &bob, 500).await;
    let never = MandateId::new(&*world.clock, &*world.random);
    for wrong in [former, theirs, never] {
        assert!(not_valid(&put(&world, next(Some(wrong), 5_000)).await));
    }
    assert_eq!(of(theirs).trim(), "active");
}

// Verifies: MOV-057 (S).
#[tokio::test(flavor = "multi_thread")]
async fn an_end_is_never_refused_to_its_owner_and_stops_every_execution() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let id = mandate(&world, &alice, &bob, 2_000).await;
    let open = quote(&world, (id, 1), (&alice, &bob), 100).await.unwrap();
    // One is stored and not yet authorised when the program stops.
    let stored = quote(&world, (id, 2), (&alice, &bob), 200).await.unwrap();
    world.engine.stop_at(1);
    assert!(pay(&world, (id, 2), &stored).await.is_err());
    world.engine.stop_at(0);
    // Neither a silent guard nor the end of the person's access keeps it from ending.
    world.outside.guard_down.store(true, Ordering::SeqCst);
    world.outside.end_of(movement::Gone::Person(alice.party));
    for by in [Module::Transfers, Module::Transfers, Module::Trust] {
        let ended = end(&world, by, id).await.unwrap();
        assert_eq!(ended.state, MovementMandateState::Ended);
    }
    assert_eq!(told(&world, id), format!("{ACTIVE} {ENDED}"));
    let late = pay(&world, (id, 1), &open).await;
    assert!(late.map_or(true, |late| late.state == MovementState::Refused));
    let mut context = world.context();
    let resumed = world.engine.resume(&mut context, i64::MAX / 2, 50).await;
    drop(resumed);
    let paid = "SELECT count(*) FROM movement.movement WHERE state = 'completed'";
    assert_eq!(world.number(paid), 0);
    assert_eq!(world.available(alice.wallet).await, 100_000);
    // The role of the module brings it not back to life.
    let live = "UPDATE movement.mandate SET state = 'active'";
    assert!(by_hand(&world, &[live]).unwrap_err().contains("denied"));
    assert!(world.db.psql("postgres", &[live]).is_err());
}

// Verifies: MOV-058 (S).
#[tokio::test(flavor = "multi_thread")]
async fn no_mandate_starts_or_ends_without_telling_the_person() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    world.outside.guard_down.store(true, Ordering::SeqCst);
    let id = MandateId::new(&*world.clock, &*world.random);
    let asked = Asked {
        id,
        payer: &alice,
        to: &bob,
        most: 2_000,
        confirmed: 2_000,
        replaces: None,
    };
    let waiting = put(&world, asked).await.unwrap();
    assert_eq!(waiting.state, MovementMandateState::Waiting);
    // Code of the module that was taken over calls the function and says nothing.
    let only = "SELECT movement.activate_mandate(id) FROM movement.mandate";
    let silent = by_hand(&world, &[only]).unwrap_err();
    assert!(silent.contains("only with its event"), "{silent}");
    // An event of the other state, or of another mandate, does not help.
    let event = |subject: &str, of: &str| {
        format!(
            "INSERT INTO movement.kit_subjects (subject, sequence) VALUES ('{subject}', 1); \
             INSERT INTO movement.kit_outbox (kind, subject, sequence, trace, data) VALUES \
             ('movement.mandateChanged.v1', '{subject}', 1, decode(repeat('01', 16), 'hex'), \
              '{{\"state\":\"{of}\"}}')"
        )
    };
    let other = MandateId::new(&*world.clock, &*world.random);
    for wrong in [
        event(&id.to_string(), ENDED),
        event(&other.to_string(), ACTIVE),
    ] {
        let refused = by_hand(&world, &[&wrong, only]).unwrap_err();
        assert!(refused.contains("only with its event"), "{refused}");
    }
    let states = "SELECT string_agg(state, ',') FROM movement.mandate";
    assert_eq!(world.db.ask(states).trim(), "waiting");
    // The engine itself tells who gets how much and how often, without the whole number.
    world.outside.guard_down.store(false, Ordering::SeqCst);
    let active = mandate(&world, &alice, &bob, 50_000).await;
    let shown = world.db.ask(&format!(
        "SELECT data FROM movement.kit_outbox WHERE subject = '{active}'"
    ));
    let number = world.wallet_number(bob.wallet);
    assert!(!shown.contains(&number), "{shown}");
    for told in [
        &number[number.len() - 4..],
        "50000",
        "MOVEMENT_RHYTHM_WEEKLY",
        &alice.party.to_string(),
    ] {
        assert!(shown.contains(told), "{told}: {shown}");
    }
    let end = "SELECT movement.end_mandate(id) FROM movement.mandate WHERE state = 'active'";
    let silent = by_hand(&world, &[end]).unwrap_err();
    assert!(silent.contains("only with its event"), "{silent}");
}

// Verifies: MOV-107 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_cancellation_frees_nothing_until_the_module_is_certain() {
    use MovementResult::{Captured, Released};
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(1_000_000).await;
    for nth in 0..10_u32 {
        let waits = shop.reserved(&alice, 1_000).await;
        let total = waits.total.unwrap().minor_units();
        let before = world.available(alice.wallet).await;
        // The program stops, or the module hears nothing: the money stays where it is.
        shop.desk.deaf.store(nth % 2 == 1, Ordering::SeqCst);
        world.engine.stop_at(nth);
        drop(cancel(world, &alice, &waits).await);
        world.engine.stop_at(0);
        world.work().await;
        assert_eq!(world.state_of(&waits), "authorised", "{nth}");
        assert_eq!(world.available(alice.wallet).await, before, "{nth}");
        assert_eq!(shop.held(&waits), (0, 0, "active".to_owned()), "{nth}");
        shop.desk.deaf.store(false, Ordering::SeqCst);
        // Asked again it hears it, and what it reports decides, also against the wish.
        cancel(world, &alice, &waits).await.unwrap();
        let asked = shop.desk.asked.lock().unwrap().last().copied();
        assert_eq!(asked.unwrap().0, waits.movement_id, "{nth}");
        let given = nth % 3 == 0;
        let result = if given { Captured } else { Released };
        shop.report(&waits, result, 1_000, true).await.unwrap();
        world.engine.stop_at(nth);
        let mut context = world.context();
        let run = world.engine.resume(&mut context, i64::MAX / 2, 50).await;
        drop(run);
        world.engine.stop_at(0);
        world.work().await;
        let (ends, back) = if given {
            ("completed", 0)
        } else {
            ("cancelled", total)
        };
        assert_eq!(world.state_of(&waits), ends, "{nth}");
        assert_eq!(world.available(alice.wallet).await, before + back, "{nth}");
    }
}

// Verifies: TRF-025 (I).
// Example: TRF-025/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn money_that_nobody_claims_comes_back_with_its_fee_where_the_rule_says_so() {
    let sent = crate::claims::sent().await;
    let world = &sent.world;
    let before = world.available(sent.alice.wallet).await;
    let waits = sent.waits(30_000).await;
    let held = before - world.available(sent.alice.wallet).await;
    assert_eq!(held, waits.total.unwrap().minor_units());
    assert!(held > 30_000);
    world.at("2026-03-18T09:00:00.000Z");
    world.turn_day("2026-03-18").await;
    world.work().await;
    assert_eq!(world.state_of(&waits), "expired");
    assert_eq!(world.available(sent.alice.wallet).await, before);
    assert_eq!(sent.journals(&waits), 2);
    let seen = get(world, &sent.alice, &waits).await.unwrap().write();
    let state = &seen["details"]["movement"]["state"];
    assert_eq!(state, "MOVEMENT_STATE_EXPIRED");
}
