// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The gate under attack.

#![allow(
    missing_docs,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::must_use_candidate,
    clippy::missing_panics_doc,
    clippy::needless_raw_string_hashes,
    clippy::unused_self,
    clippy::unused_async_trait_impl,
    reason = "test programs have no public interface; helpers shared between test files; a failed step stops the test; the test knows the shape of its data; small fixed numbers, and an overflow stops the test; one case is told in one place; the test reads its surroundings and starts programs; the test starts programs and keeps its own state; test helpers; test helpers stop the test; texts are written as sent; helpers keep the form of the fixture; the test double answers at once"
)]

mod forms;
mod world;

use std::sync::Arc;

use proofs::{Amount, GateResult, Hash, Instruction, Scope};
use tokio::sync::Notify;
use wallet_gate::{Message, Proof, Refusal};

use world::{
    CREDENTIAL, NOON, REGISTRATION, World, body, instruction, message, payment, proof, proof_of,
    reply, signatures, stop, text,
};

async fn send(world: &World, one: &Message, proofs: &[Proof]) -> Result<(), Refusal> {
    let answer = world.gate.send(&world.connector(), one, proofs).await;
    answer.map(|_| ())
}

async fn refused(world: &World, one: &Message, proofs: &[Proof], why: Refusal) {
    let said = String::from_utf8_lossy(&one.body).into_owned();
    assert_eq!(send(world, one, proofs).await, Err(why), "{said}");
}

// Verifies: GRD-070, GRD-071, GRD-072, GRD-074, PRF-009.
// Example: GRD-071/a.
#[tokio::test]
async fn exactly_the_checked_bytes_leave_once_and_a_statement_says_so() {
    let world = World::new().await;
    let one = payment(1);
    let other_account = message("pay", "/payments", &body("500.00", "1000124", 1));
    refused(&world, &other_account, &[proof(1)], Refusal::PermitInvalid).await;
    assert_eq!(world.outside.count(), 0, "the network receives nothing");
    let given = proof(1);
    let who = world.connector();
    let answer = world
        .gate
        .send(&who, &one, std::slice::from_ref(&given))
        .await;
    let answer = answer.unwrap();
    assert_eq!(answer.statements.len(), 1);
    let sent = world.outside.received.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body, one.body);
    assert_eq!(sent[0].target, "https://api.netx.example/payments");
    assert_eq!(sent[0].credential, CREDENTIAL.as_bytes());
    let said = format!("{:?}", answer.statements);
    assert!(!said.contains(CREDENTIAL));
    // What the connector program may tell later is held against what the gate has signed.
    let statement = world::verified(&answer.statements[0]);
    let body = statement.body();
    let request = [b"POST /payments\n\n".as_slice(), &one.body].concat();
    assert_eq!(body.request_hash, Hash::of(&request));
    assert_eq!(body.permit, Hash::of(given.permit.as_bytes()));
    assert_eq!(body.instruction, Hash::of(given.instruction.as_bytes()));
    assert!(matches!(&body.result, GateResult::Answered(got) if got.status == text("accepted")));
    let kept = "SELECT count(*) FROM gate.record WHERE request IS NOT NULL \
                AND position(convert_to('1000123', 'UTF8') in request) = 0 \
                AND cardinality(statements) = 1";
    assert_eq!(world.count(kept).await, 1);
    refused(
        &world,
        &one,
        std::slice::from_ref(&given),
        Refusal::AlreadyUsed,
    )
    .await;
    // Another permit for the same request key is the same payment.
    let again = proof_of(7, &instruction(1), 0);
    refused(&world, &one, &[again], Refusal::AlreadyUsed).await;
    assert_eq!(world.outside.count(), 1);
}

// Verifies: GRD-071, GRD-072, PRF-009.
// Example: PRF-009/a.
#[tokio::test]
async fn a_permit_for_something_else_sends_nothing() {
    let world = World::new().await;
    let good = body("500.00", "1000123", 1);
    for changed in [
        body("5000.00", "1000123", 1),
        body("500", "1000123", 1),
        body("500.0", "1000123", 1),
        body("0500.00", "1000123", 1),
        body("5.00e2", "1000123", 1),
        body("500.00 ", "1000123", 1),
        body("500.00", "1000123", 2),
        good.replace("ETB", "USD"),
        good.replace("BKQ1", "OTHR"),
    ] {
        let one = message("pay", "/payments", &changed);
        refused(&world, &one, &[proof(1)], Refusal::PermitInvalid).await;
    }
    let one = payment(1);
    let changed = |change: fn(&mut Instruction)| {
        let mut wanted = instruction(1);
        change(&mut wanted);
        proof_of(1, &wanted, 0)
    };
    for other in [
        // Another system, amount, cell, or a permit beside another instruction.
        changed(|one| one.connector = Some(text("nety"))),
        changed(|one| one.amount = Amount::new(50_001).unwrap()),
        proof_of(1, &instruction(1), 1),
        Proof {
            permit: proof(2).permit,
            ..proof(1)
        },
    ] {
        refused(&world, &one, &[other], Refusal::PermitInvalid).await;
    }
    refused(&world, &one, &[], Refusal::PermitInvalid).await;
    // Another time: from `not_after` on.
    world
        .at
        .0
        .store(NOON + 600_000, std::sync::atomic::Ordering::SeqCst);
    refused(&world, &one, &[proof(1)], Refusal::PermitInvalid).await;
    assert_eq!(world.outside.count(), 0);
    let alarms = "SELECT count(*) FROM gate.alarm WHERE reason = 'PERMIT_INVALID'";
    assert!(world.count(alarms).await > 10);
}

// Verifies: GRD-071.
#[tokio::test]
async fn what_two_readers_could_read_in_two_ways_is_refused() {
    let world = World::new().await;
    let good = body("500.00", "1000123", 1);
    let end = good.len() - 1;
    for changed in [
        good.replacen('{', r#"{"amount":"9.00","#, 1),
        good.replacen('{', r#"{"Amount":"9.00","#, 1),
        good.replacen('{', r#"{"\u0061mount":"9.00","#, 1),
        good.replace("500.00", r"500\u002e00"),
        good.replace(r#""500.00""#, "500.00"),
        good.replacen('{', r#"{"other":"x","#, 1),
        good.replace(r#""kind":"credit""#, r#""kind":{}"#),
        format!("{good}{good}"),
        format!("[{good},{good}]"),
        format!("{}//\n}}", &good[..end]),
        format!("\u{feff}{good}"),
    ] {
        let one = message("pay", "/payments", &changed);
        refused(&world, &one, &[proof(1)], Refusal::Message).await;
    }
    assert_eq!(world.outside.count(), 0);
}

// Verifies: GRD-072.
#[tokio::test]
async fn the_number_of_a_minute_is_not_passed_by_sending_at_once() {
    let world = World::new().await;
    let mut running = tokio::task::JoinSet::new();
    for n in 1..=6 {
        let (gate, who) = (world.gate.clone(), world.connector());
        running.spawn(async move { gate.send(&who, &payment(n), &[proof(n)]).await.is_ok() });
    }
    let sent = running
        .join_all()
        .await
        .into_iter()
        .filter(|ok| *ok)
        .count();
    assert_eq!((sent, world.outside.count()), (3, 3));
}

// Verifies: GRD-073, PRF-009.
// Verifies: SCR-042.
// Example: GRD-073/a.
#[tokio::test]
async fn what_is_not_registered_does_not_leave() {
    let world = World::new().await;
    let good = payment(1);
    let with = |change: &dyn Fn(&mut Message)| {
        let mut one = good.clone();
        change(&mut one);
        one
    };
    for one in [
        with(&|one| one.path = "/settlement-account".to_owned()),
        with(&|one| one.path = "/payments?to=other".to_owned()),
        with(&|one| one.method = "PUT".to_owned()),
        with(&|one| one.operation = "change".to_owned()),
        with(&|one| one.headers = vec![("host".to_owned(), "evil.example".to_owned())]),
        with(&|one| one.headers = vec![("x-api-key".to_owned(), "mine".to_owned())]),
        with(&|one| {
            let value = "a\r\nhost: evil.example".to_owned();
            one.headers = vec![("content-type".to_owned(), value)];
        }),
    ] {
        refused(&world, &one, &[proof(1)], Refusal::NotRegistered).await;
    }
    let engine = world.gate.send(&world.watch(), &good, &[proof(1)]).await;
    assert_eq!(engine.err(), Some(Refusal::NotAllowed));
    // Money through the operation without money, with and without a permit.
    let money = message("enquiry", "/enquiry", &body("500.00", "1000123", 1));
    refused(&world, &money, &[], Refusal::Message).await;
    let enquiry = message("enquiry", "/enquiry", r#"{"account":"1000123"}"#);
    refused(&world, &enquiry, &[proof(1)], Refusal::PermitInvalid).await;
    assert_eq!(world.outside.count(), 0);
    // A registration that names a path with money again as one without is void.
    let twice = REGISTRATION.replace(r#""path":"/enquiry""#, r#""path":"/payments""#);
    let unsafe_header = REGISTRATION.replace(r#"["content-type"]"#, r#"["x-forwarded-host"]"#);
    let plain = REGISTRATION.replace("https://", "http://");
    let user = REGISTRATION.replace("api.netx.example", "api.netx.example@evil.example");
    let joined = REGISTRATION.replacen(r#"":",{"at":"/account"}"#, r#"{"at":"/account"}"#, 1);
    assert_ne!(joined, REGISTRATION);
    for wrong in [twice, unsafe_header, plain, user, joined] {
        assert_eq!(wallet_gate::digest(wrong.as_bytes()), None);
    }
    // Enquiries pass without a permit at their rate, and only size and hash are kept.
    send(&world, &enquiry, &[]).await.unwrap();
    send(&world, &enquiry, &[]).await.unwrap();
    refused(&world, &enquiry, &[], Refusal::Rate).await;
    let hashed = "SELECT count(*) FROM gate.record WHERE request IS NULL AND answer IS NULL";
    assert_eq!(world.count(hashed).await, 2);
}

// Verifies: GRD-073, GRD-076.
#[tokio::test]
async fn a_registration_counts_with_two_persons_and_never_goes_back() {
    let world = World::new().await;
    let later = REGISTRATION.replace(r#""version":1"#, r#""version":2"#);
    let mut forged = signatures(&later, [11, 12]);
    forged[1].signature = forged[0].signature.clone();
    for wrong in [
        signatures(&later, [11, 11]),
        signatures(REGISTRATION, [11, 12]),
        forged,
        signatures(&later, [11, 12])[..1].to_vec(),
    ] {
        let answer = world.gate.register(later.as_bytes(), &wrong).await;
        assert_eq!(answer, Err(Refusal::NotRegistered));
    }
    let second = world.second().await;
    world.register(&second, &later).await;
    let old = signatures(REGISTRATION, [11, 12]);
    let answer = second.register(REGISTRATION.as_bytes(), &old).await;
    assert_eq!(answer, Err(Refusal::NotRegistered));
    // The instance that still holds the old version sends nothing.
    refused(&world, &payment(1), &[proof(1)], Refusal::NotRegistered).await;
    assert_eq!(world.outside.count(), 0);
}

// Verifies: GRD-072.
#[tokio::test]
async fn the_same_permit_counts_once_also_at_once_and_on_two_instances() {
    let world = World::new().await;
    let second = world.second().await;
    let (one, given, who) = (payment(1), [proof(1)], world.connector());
    let (a, b) = tokio::join!(
        world.gate.send(&who, &one, &given),
        second.send(&who, &one, &given)
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert_eq!(world.outside.count(), 1);
}

// Verifies: GRD-072.
#[tokio::test]
async fn number_and_amount_of_a_minute_are_held_across_instances() {
    let world = World::new().await;
    let second = world.second().await;
    let who = world.connector();
    for n in 1..=3 {
        send(&world, &payment(n), &[proof(n)]).await.unwrap();
    }
    let fourth = second.send(&who, &payment(4), &[proof(4)]).await;
    assert_eq!(fourth.err(), Some(Refusal::Rate));
    world
        .at
        .0
        .store(NOON + 60_000, std::sync::atomic::Ordering::SeqCst);
    send(&world, &payment(4), &[proof(4)]).await.unwrap();
    // ETB 10,000.00 is the most of a minute; 500.00 of them are used.
    let mut large = instruction(5);
    large.amount = Amount::new(1_000_000).unwrap();
    let one = message("pay", "/payments", &body("10000.00", "1000123", 5));
    refused(&world, &one, &[proof_of(5, &large, 0)], Refusal::Rate).await;
    assert_eq!(world.outside.count(), 4);
}

// Verifies: GRD-072, GRD-074.
#[tokio::test]
async fn after_a_crash_between_check_and_answer_it_is_never_sent_again() {
    let world = World::new().await;
    *world.outside.hold.lock().unwrap() = Some(Arc::new(Notify::new()));
    let (gate, who) = (world.gate.clone(), world.connector());
    let running = tokio::spawn(async move {
        let _ = gate.send(&who, &payment(1), &[proof(1)]).await;
    });
    let wait = std::time::Duration::from_secs(20);
    let arrived = tokio::time::timeout(wait, world.outside.arrived.notified()).await;
    arrived.unwrap();
    running.abort();
    assert!(running.await.is_err());
    *world.outside.hold.lock().unwrap() = None;
    let restarted = world.second().await;
    let answer = restarted
        .send(&world.connector(), &payment(1), &[proof(1)])
        .await;
    assert_eq!(answer.err(), Some(Refusal::OutcomeUnknown));
    assert_eq!(world.outside.count(), 1);
}

// Verifies: GRD-074.
#[tokio::test]
async fn no_answer_a_redirect_or_an_echo_of_the_credential_gives_nothing_to_believe() {
    let world = World::new().await;
    let who = world.connector();
    let echo = format!(r#"{{"status":"accepted","seen":"{CREDENTIAL}"}}"#);
    world.outside.replies.lock().unwrap().extend([
        None,
        Some(reply(302, "")),
        Some(reply(200, &echo)),
    ]);
    for n in 1..=3 {
        let answer = world.gate.send(&who, &payment(n), &[proof(n)]).await;
        let answer = answer.unwrap();
        assert!(answer.reply.is_none(), "{n}");
        assert_eq!(answer.statements.len(), 1);
    }
    assert_eq!(world.outside.count(), 3, "no redirect is followed");
    let unknown = "SELECT count(*) FROM gate.used WHERE state = 'no_answer'";
    assert_eq!(world.count(unknown).await, 2);
    let kept = "SELECT count(*) FROM gate.record WHERE answer IS NOT NULL";
    assert_eq!(world.count(kept).await, 0);
}

// Verifies: GRD-072, GRD-073.
#[tokio::test]
async fn the_role_of_the_gate_cannot_undo_a_use_a_count_or_a_stop() {
    let world = World::new().await;
    send(&world, &payment(1), &[proof(1)]).await.unwrap();
    world
        .gate
        .put_stop(&world.watch(), &stop(1, Scope::Cell))
        .await
        .unwrap();
    let module = world.as_module().await;
    for sql in [
        "DELETE FROM gate.used",
        "UPDATE gate.used SET state = 'sending'",
        "DELETE FROM gate.sent",
        "DELETE FROM gate.stop",
        "UPDATE gate.stop SET holds = false",
        "UPDATE gate.head SET version = 0",
        "DELETE FROM gate.record",
        "DELETE FROM gate.alarm",
    ] {
        assert!(module.execute(sql, &[]).await.is_err(), "{sql}");
    }
    let back = "SELECT gate.register(0, ''::bytea)";
    let went: bool = module.query_one(back, &[]).await.unwrap().get(0);
    assert!(!went);
    let finished = "SELECT gate.finish(array(SELECT permit FROM gate.used), 'unsent')";
    module.execute(finished, &[]).await.unwrap();
    let answered = "SELECT count(*) FROM gate.used WHERE state = 'answered'";
    assert_eq!(world.count(answered).await, 1);
}
