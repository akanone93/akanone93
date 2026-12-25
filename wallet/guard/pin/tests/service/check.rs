// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `GetNumber` and `CheckPin`: what is compared, what is counted and what is refused.

use std::time::Duration;

use proofs::{
    Algorithm, Entry as Act, Env, Expected, Key, Keys, PinChannel, PinProof, PinPurpose,
    SignedBytes, Statement, Tolerance, Word as _,
};
use wallet_pin::{CheckPin, Maker, Missing, PinError, PinState};

use crate::keys::PROOF_KEY;
use crate::world::{CELL, PINS, Phone, SERVICE, World, party, w};

const MINUTE: u64 = 60_000;
const PIN: &str = PINS[0];
const WRONG: &str = PINS[1];
const OTHER: &str = PINS[2];

/// A world with one person who has a PIN.
async fn one_person() -> (World, proofs::PartyId, Phone) {
    let world = World::new().await;
    let (person, phone) = (party(1), Phone::new(1));
    world.register(&person, &phone, PIN).await;
    (world, person, phone)
}

fn wait(minutes: u64) -> PinError {
    PinError::Wait {
        after: Duration::from_secs(minutes * 60),
    }
}

// Verifies: IDN-002, IDN-003, IDN-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_right_pin_gives_one_proof_and_the_same_call_the_same_one() {
    let (world, person, phone) = one_person().await;
    let call = world.check(&person, &phone, PIN).await;
    let key = world.call_key();
    let proof = world.service.check_pin(&key, &call).await.unwrap();
    let public = &world.keys.0.proof_public;
    let registered = Key::new::<PinProof>(
        w(PROOF_KEY),
        Algorithm::Es256,
        w(SERVICE),
        w(CELL),
        Env::Test,
        public,
    );
    let keys = Keys::new(vec![registered.unwrap()]).unwrap();
    let expected = Expected {
        issuer: SERVICE,
        audience: "identity",
        cell: &w(CELL),
        env: Env::Test,
        now: world.clock.now(),
        tolerance: Tolerance::default(),
    };
    let statement = Statement::received(proof.clone())
        .verify::<PinProof>(&expected, &keys)
        .unwrap();
    let usage = statement.entry().entered();
    let statement = statement.use_once(usage).unwrap();
    let body = statement.body();
    let signed = SignedBytes::new(&w(CELL), &call.entry.content, &call.entry.shown);
    assert!(body.subject == person && body.purpose == PinPurpose::SignIn);
    assert!(body.signed_hash == signed.hash() && body.channel == PinChannel::App);
    assert_eq!(body.device.as_str(), phone.device.as_str());

    let hashed = world.keys.0.hashed.count();
    let again = world.service.check_pin(&key, &call).await.unwrap();
    assert_eq!(again, proof);
    assert_eq!(
        world.keys.0.hashed.count(),
        hashed,
        "nothing is compared again"
    );

    let other = world.check(&person, &phone, PIN).await;
    let reused = world.service.check_pin(&key, &other).await;
    assert_eq!(reused, Err(PinError::KeyReused));
    world.assert_no_pin();
}

// Verifies: IDN-006, IDN-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_pin_gives_no_proof_and_counts_once_however_often_it_is_sent() {
    let (world, person, phone) = one_person().await;
    let signed = world.keys.0.signed.count();
    let call = world.check(&person, &phone, WRONG).await;
    let key = world.call_key();
    for _ in 0..3 {
        let answer = world.service.check_pin(&key, &call).await;
        assert_eq!(answer, Err(PinError::Wrong { attempts_left: 4 }));
    }
    assert_eq!(world.tries(&person).await, 1);
    assert_eq!(world.keys.0.signed.count(), signed);
    world.guess(&person, &phone, PIN).await.unwrap();
    assert_eq!(
        world.tries(&person).await,
        0,
        "a right PIN begins the count again"
    );
    world.assert_no_pin();
}

// Verifies: IDN-007, IDN-008.
// Example: IDN-008/a.
#[tokio::test(flavor = "multi_thread")]
async fn waits_grow_the_fifth_locks_and_a_clock_set_back_shortens_nothing() {
    let (world, person, phone) = one_person().await;
    for left in [4, 3, 2] {
        let answer = world.guess(&person, &phone, WRONG).await;
        assert_eq!(
            answer,
            Err(PinError::Wrong {
                attempts_left: left
            })
        );
    }
    assert_eq!(world.guess(&person, &phone, PIN).await, Err(wait(1)));
    let present = world.clock.now().as_millis();
    world.clock.set(present - 10 * MINUTE);
    assert_eq!(world.guess(&person, &phone, PIN).await, Err(wait(11)));
    assert_eq!(world.tries(&person).await, 3);
    world.clock.set(present + MINUTE);
    let fourth = world.guess(&person, &phone, WRONG).await;
    assert_eq!(fourth, Err(PinError::Wrong { attempts_left: 1 }));
    assert_eq!(world.guess(&person, &phone, PIN).await, Err(wait(15)));
    world.clock.pass(15 * MINUTE);
    let fifth = world.guess(&person, &phone, WRONG).await;
    assert_eq!(fifth, Err(PinError::Wrong { attempts_left: 0 }));
    world.clock.pass(1000 * MINUTE);
    assert_eq!(
        world.guess(&person, &phone, PIN).await,
        Err(PinError::Locked)
    );
    let state = world.service.get_state(&person).await.unwrap();
    assert!(matches!(state.state, PinState::Locked));
    assert_eq!(state.attempts_left, Some(0));
    let locked = "SELECT count(*) FROM pin.signal WHERE kind = 'pin_locked'";
    assert_eq!(world.db.count(locked).await, 1);
    world.assert_no_pin();
}

// Verifies: IDN-006.
// Example: IDN-006/a.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guesses_at_the_same_moment_on_two_instances_each_count() {
    let (world, person, phone) = one_person().await;
    let mut calls = Vec::new();
    for number in 0..20 {
        let call = world.check(&person, &phone, WRONG).await;
        let service = if number % 2 == 0 {
            world.service.clone()
        } else {
            world.other.clone()
        };
        calls.push((service, world.call_key(), call));
    }
    let running: Vec<_> = calls
        .into_iter()
        .map(|(service, key, call)| {
            tokio::spawn(async move { service.check_pin(&key, &call).await })
        })
        .collect();
    let (mut wrong, mut waiting) = (0, 0);
    for one in running {
        match one.await.unwrap() {
            Err(PinError::Wrong { .. }) => wrong += 1,
            Err(PinError::Wait { .. }) => waiting += 1,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!((wrong, waiting), (3, 17));
    assert_eq!(world.tries(&person).await, 3);
    let compared = "SELECT count(*) FROM pin.answer WHERE matched IS FALSE";
    assert_eq!(world.db.count(compared).await, 3);
    world.assert_no_pin();
}

// Verifies: IDN-006, IDN-007, IDN-008.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_an_unknown_a_waiting_and_a_locked_one_cost_the_same_work() {
    let (world, person, phone) = one_person().await;
    let work = || world.keys.0.hashed.count();
    let mut measure = Vec::new();
    for (number, who) in [(1, &person), (2, &party(9))] {
        let call = world.check(who, &phone, WRONG).await;
        let before = work();
        let answer = world.service.check_pin(&world.call_key(), &call).await;
        measure.push((number, work() - before));
        assert!(answer.is_err());
    }
    for _ in 0..2 {
        world.guess(&person, &phone, WRONG).await.unwrap_err();
    }
    let before = work();
    assert_eq!(world.guess(&person, &phone, WRONG).await, Err(wait(1)));
    measure.push((3, work() - before));
    for minutes in [1, 15] {
        world.clock.pass(minutes * MINUTE);
        world.guess(&person, &phone, WRONG).await.unwrap_err();
    }
    let before = work();
    let locked = world.guess(&person, &phone, WRONG).await;
    assert_eq!(locked, Err(PinError::Locked));
    measure.push((4, work() - before));
    assert_eq!(measure, [(1, 1), (2, 1), (3, 1), (4, 1)]);
    world.assert_no_pin();
}

// Verifies: IDN-003, IDN-012.
// Example: IDN-003/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_envelope_that_is_used_old_or_for_something_else_is_refused_uncounted() {
    let (world, person, phone) = one_person().await;
    let (stranger, second_phone) = (party(2), Phone::new(2));
    world.register(&stranger, &second_phone, OTHER).await;
    let used = world.check(&person, &phone, PIN).await;
    world
        .service
        .check_pin(&world.call_key(), &used)
        .await
        .unwrap();
    let hashed = world.keys.0.hashed.count();
    let refused = |call: CheckPin| {
        let world = &world;
        async move {
            let answer = world.service.check_pin(&world.call_key(), &call).await;
            assert_eq!(answer, Err(PinError::EnvelopeInvalid));
        }
    };
    refused(used).await;

    // Sealed for one content, sent with another.
    let mut moved = world.check(&person, &phone, PIN).await;
    let content = world.content(&Act::SignIn, &world.session());
    moved.entry.content = content.write().unwrap().into_bytes();
    refused(moved).await;

    let late = world.check(&person, &phone, PIN).await;
    world.clock.pass(2 * MINUTE);
    refused(late).await;

    let mut purpose = world.check(&person, &phone, PIN).await;
    purpose.purpose = PinPurpose::View;
    refused(purpose).await;

    let mut theirs = world.check(&person, &phone, PIN).await;
    theirs.party = stranger.clone();
    refused(theirs).await;

    let mut phoned = world.check(&person, &phone, PIN).await;
    phoned.entry.maker = second_phone.maker();
    refused(phoned).await;

    let content = world.content(&Act::SignIn, &world.session());
    let device = phone.thumbprint().write();
    let mut typed = world.typed(&person, content, PIN, &device).await;
    typed.sheet.kid = "pin-envelope-0".into();
    let other_key = CheckPin {
        party: person.clone(),
        purpose: PinPurpose::SignIn,
        entry: world.entry(&typed, phone.maker()),
        approval: None,
        proofs: Vec::new(),
    };
    refused(other_key).await;

    assert_eq!(world.tries(&person).await, 0);
    assert_eq!(world.tries(&stranger).await, 0);
    assert_eq!(world.keys.0.hashed.count(), hashed, "no PIN was compared");
    let signals = "SELECT count(*) FROM pin.signal WHERE kind = 'envelope_refused'";
    assert!(world.db.count(signals).await >= 6);
    world.assert_no_pin();
}

// Verifies: IDN-114.
// Example: IDN-114/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_envelope_of_ussd_needs_the_statement_of_the_gateway() {
    let (world, person, _) = one_person().await;
    let session = "session-1";
    let ussd = |statement: Option<&'static str>| {
        let (world, person) = (&world, &person);
        async move {
            let content = world.content(&Act::SignIn, &world.session());
            let typed = world.typed(person, content, PIN, session).await;
            let mut entry = world.entry(
                &typed,
                Maker::Ussd {
                    input: String::new(),
                },
            );
            let input = match statement {
                None => world.secret_seen(session, &entry.envelope),
                Some("other envelope") => world.secret_seen(session, b"another"),
                Some("other session") => world.secret_seen("session-2", &entry.envelope),
                Some(invented) => invented.to_owned(),
            };
            entry.maker = Maker::Ussd { input };
            let call = CheckPin {
                party: person.clone(),
                purpose: PinPurpose::SignIn,
                entry,
                approval: None,
                proofs: Vec::new(),
            };
            world.service.check_pin(&world.call_key(), &call).await
        }
    };
    let hashed = world.keys.0.hashed.count();
    for wrong in ["invented", "", "other envelope", "other session"] {
        assert_eq!(ussd(Some(wrong)).await, Err(PinError::EnvelopeInvalid));
    }
    assert_eq!(world.keys.0.hashed.count(), hashed);
    assert_eq!(world.tries(&person).await, 0);
    ussd(None).await.unwrap();
    world.assert_no_pin();
}

// Verifies: IDN-010, IDN-125.
// Example: IDN-125/a.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_key_service_no_attempt_is_lost() {
    let (world, person, phone) = one_person().await;
    let gone = Err(PinError::NotAvailable(Missing::KeyService));
    let parts = world.keys.0.clone();
    for service in [&parts.agreed, &parts.hashed] {
        let call = world.check(&person, &phone, WRONG).await;
        service.stop();
        let answer = world.service.check_pin(&world.call_key(), &call).await;
        assert_eq!(answer, gone);
        service.start();
        assert_eq!(world.tries(&person).await, 0);
    }
    // The comparison is done, the proof cannot be signed: the same call brings it later.
    let call = world.check(&person, &phone, PIN).await;
    let key = world.call_key();
    parts.signed.stop();
    assert_eq!(world.service.check_pin(&key, &call).await, gone);
    parts.signed.start();
    world.service.check_pin(&key, &call).await.unwrap();
    assert_eq!(world.tries(&person).await, 0);
    world.assert_no_pin();
}

/// Makes every statement of this kind fail, as a stop at this place would.
async fn break_at(world: &World, table: &str, action: &str, when: &str) {
    let sql = format!(
        "CREATE OR REPLACE FUNCTION public.stop_here() RETURNS trigger LANGUAGE plpgsql \
         AS $$ BEGIN RAISE EXCEPTION 'stopped'; END $$; \
         CREATE TRIGGER stop_here BEFORE {action} ON pin.{table} FOR EACH ROW \
         WHEN ({when}) EXECUTE FUNCTION public.stop_here()"
    );
    world.db.run(&sql).await;
}

// Verifies: IDN-006, IDN-010.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_after_any_statement_gives_no_further_attempt() {
    let (world, person, phone) = one_person().await;
    // Table, action, condition, and whether the attempt was stored before the stop.
    let places = [
        ("one_time_number", "UPDATE", "true", false),
        ("verifier", "UPDATE", "NEW.tries > OLD.tries", false),
        ("answer", "INSERT", "true", false),
        ("answer", "UPDATE", "NEW.matched IS NOT NULL", true),
        ("verifier", "UPDATE", "NEW.round > OLD.round", true),
        ("answer", "UPDATE", "NEW.proof IS NOT NULL", false),
    ];
    for (table, action, when, stays) in places {
        for pin in [PIN, WRONG] {
            let right = pin == PIN;
            let only_right = when.contains("round") || when.contains("proof");
            if only_right && !right {
                continue;
            }
            let call = world.check(&person, &phone, pin).await;
            let key = world.call_key();
            break_at(&world, table, action, when).await;
            let stopped = world.service.check_pin(&key, &call).await;
            assert_eq!(
                stopped,
                Err(PinError::NotAvailable(Missing::Database)),
                "{table} {when}"
            );
            assert_eq!(
                world.tries(&person).await,
                i64::from(stays),
                "{table} {when}"
            );
            world
                .db
                .run(&format!("DROP TRIGGER stop_here ON pin.{table}"))
                .await;
            let again = world.service.check_pin(&key, &call).await;
            assert_eq!(again.is_ok(), right, "{table} {when}");
            assert_eq!(
                world.tries(&person).await,
                i64::from(!right),
                "{table} {when}"
            );
            world.guess(&person, &phone, PIN).await.unwrap();
        }
    }
    world.assert_no_pin();
}

// Verifies: IDN-012.
#[tokio::test(flavor = "multi_thread")]
async fn a_number_is_given_with_the_newest_key_and_runs_out() {
    let (world, person, _) = one_person().await;
    let call = wallet_pin::GetNumber {
        party: Some(person),
        purpose: PinPurpose::Approve,
        signed_hash: proofs::Hash::of(b"bytes"),
    };
    let number = world.service.get_number(&call).await.unwrap();
    assert_eq!(number.expires_at, world.clock.at(2 * MINUTE));
    assert_eq!(number.public_key, b"envelope key 1");
    let kept = "SELECT count(*) FROM pin.one_time_number WHERE used_by IS NULL";
    assert_eq!(world.db.count(kept).await, 1);
    world.clock.pass(2 * MINUTE);
    assert!(world.service.clean().await.unwrap() > 0);
    assert_eq!(world.db.count(kept).await, 0);
    let late = 500 * 24 * 60 * MINUTE;
    world.clock.pass(late);
    let none = world
        .service
        .get_number(&call)
        .await
        .map(|number| number.expires_at);
    assert_eq!(none, Err(PinError::NotAvailable(Missing::KeyService)));
}

// Verifies: IDN-006, IDN-008.
// Example: IDN-008/a.
#[tokio::test(flavor = "multi_thread")]
async fn guesses_in_the_app_and_on_ussd_are_one_count() {
    let (world, person, phone) = one_person().await;
    let session = "session-1";
    for (on_ussd, pause) in [(false, 0), (false, 0), (false, 0), (true, 1), (true, 15)] {
        world.clock.pass(pause * MINUTE);
        if on_ussd {
            let content = world.content(&Act::SignIn, &world.session());
            let typed = world.typed(&person, content, WRONG, session).await;
            let mut entry = world.entry(
                &typed,
                Maker::Ussd {
                    input: String::new(),
                },
            );
            let input = world.secret_seen(session, &entry.envelope);
            entry.maker = Maker::Ussd { input };
            let call = CheckPin {
                party: person.clone(),
                purpose: PinPurpose::SignIn,
                entry,
                approval: None,
                proofs: Vec::new(),
            };
            let answer = world.service.check_pin(&world.call_key(), &call).await;
            assert!(matches!(answer, Err(PinError::Wrong { .. })), "{answer:?}");
        } else {
            world.guess(&person, &phone, WRONG).await.unwrap_err();
        }
    }
    assert_eq!(
        world.guess(&person, &phone, PIN).await,
        Err(PinError::Locked)
    );
    world.assert_no_pin();
}

// Verifies: IDN-004.
#[tokio::test(flavor = "multi_thread")]
async fn two_persons_with_one_pin_have_nothing_stored_in_common() {
    let (world, _, _) = one_person().await;
    world.register(&party(2), &Phone::new(2), PIN).await;
    let kinds = "SELECT count(DISTINCT salt) + count(DISTINCT mac) FROM pin.verifier";
    assert_eq!(world.db.count(kinds).await, 4);
    world.assert_no_pin();
}
