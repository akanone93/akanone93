// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A movement that was stored before its payer, the session or the phone ended is not carried
//! out (`IDN-054`), and nothing is authorised while the stream of ends says nothing.

use kit_contract::Hash;
use movement::{Gone, Movement, MovementState};

use crate::world::{Person, World, key};

/// A movement that is stored and not yet checked: the program ends right after storing it.
async fn stored(world: &World, from: &Person, to: &Person, units: i64) {
    let quote = world.quote(from, to.wallet, units).await.unwrap();
    world.engine.stop_at(1);
    let of_key = key(world.next());
    assert!(world.submit(from, &quote, of_key, true).await.is_err());
    world.engine.stop_at(0);
}

async fn resumed(world: &World) -> bool {
    let done = world
        .engine
        .resume(&mut world.context(), i64::MAX, 10)
        .await;
    done.is_ok()
}

fn states(world: &World) -> String {
    let asked = "SELECT string_agg(state || coalesce(' ' || reason, ''), ',' ORDER BY amount) \
         FROM movement.movement";
    world.db.ask(asked).trim().to_owned()
}

fn phone_key() -> Hash {
    Hash::parse(&"ab".repeat(32)).unwrap()
}

// Verifies: IDN-054.
#[tokio::test(flavor = "multi_thread")]
async fn what_ended_after_it_was_stored_pays_nothing() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let mut ended = Vec::new();
    for _ in 0..3 {
        ended.push(world.person(10_000).await);
    }
    for (one, units) in ended.iter().zip([1_000, 1_001, 1_002]) {
        stored(&world, one, &bob, units).await;
    }
    world.outside.end_of(Gone::Person(ended[0].party));
    world.outside.end_of(Gone::Session(ended[1].session));
    // The key that every phone of this world has: it ends the third payer as well.
    world.outside.end_of(Gone::Key(phone_key()));
    assert!(resumed(&world).await);
    assert_eq!(
        states(&world),
        "refused WLT-1430,refused WLT-1380,refused WLT-1370"
    );
    assert_eq!(world.available(bob.wallet).await, 0);
    for one in &ended {
        assert_eq!(world.available(one.wallet).await, 10_000);
    }
    world.consistent();
}

// Verifies: IDN-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_who_may_sign_in_again_pays_again_with_the_new_session() {
    let world = World::new().await;
    let (mut alice, bob) = (world.person(10_000).await, world.person(0).await);
    world.pay(&alice, bob.wallet, 100).await;
    world.outside.end_of(Gone::Person(alice.party));
    world.outside.end_of(Gone::Session(alice.session));
    let quote = world.quote(&alice, bob.wallet, 200).await.unwrap();
    let old = world.submit(&alice, &quote, key(90), true).await.unwrap();
    assert_eq!(old.state, MovementState::Refused);
    // Unblocked: the sign-in gives a new session, and the end of before does not count.
    std::thread::sleep(std::time::Duration::from_millis(5));
    alice.session = kit_ids::SessionId::new(&*world.clock, &*world.random);
    let again: Movement = world.pay(&alice, bob.wallet, 300).await;
    assert_eq!(again.state, MovementState::Completed);
    assert_eq!(world.available(bob.wallet).await, 400);
}

// Verifies: IDN-054, MOV-014 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_movement_waits_while_the_stream_is_silent_and_catches_up() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_000).await, world.person(0).await);
    let carol = world.person(10_000).await;
    world.pay(&carol, bob.wallet, 10).await;
    stored(&world, &alice, &bob, 1_000).await;
    world
        .outside
        .deaf
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let quote = world.quote(&carol, bob.wallet, 20).await.unwrap();
    assert!(world.submit(&carol, &quote, key(91), true).await.is_err());
    assert!(!resumed(&world).await);
    assert_eq!(states(&world), "completed,received,received");
    assert_eq!(world.available(bob.wallet).await, 10);
    // Ended while the stream was broken: it goes on from where it was and finds it.
    world.outside.end_of(Gone::Session(alice.session));
    world
        .outside
        .deaf
        .store(false, std::sync::atomic::Ordering::SeqCst);
    world.outside.asked_after.lock().unwrap().clear();
    assert!(resumed(&world).await);
    assert_eq!(states(&world), "completed,completed,refused WLT-1380");
    let asked = world.outside.asked_after.lock().unwrap()[0].clone();
    assert_eq!(asked.as_deref(), Some("0"));
    assert_eq!(world.available(bob.wallet).await, 30);
}

// Verifies: IDN-054, MOV-016 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_itself_authorises_nothing_of_an_ended_confirmer() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_000).await, world.person(0).await);
    stored(&world, &alice, &bob, 1_000).await;
    let engine = |sql: &str| world.db.psql("engine", &["SET ROLE movement_write", sql]);
    for write in [
        "INSERT INTO movement.ended VALUES ('session', 'x', 1, gen_random_uuid())",
        "DELETE FROM movement.ended",
        "UPDATE movement.watch SET since_ms = 0",
        "UPDATE movement.confirmer SET at_ms = 0",
        "INSERT INTO movement.confirmer (movement_id, party, at_ms, cause_id) \
         SELECT id, 'x', 1, cause_id FROM movement.movement",
    ] {
        assert!(
            engine(write).unwrap_err().contains("permission denied"),
            "{write}"
        );
    }
    // Nothing has been read yet of the time before; then the session ends.
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', decode(repeat('01', 16), 'hex'), \
        sha256('r'), 'test', NULL, NULL)";
    let noted = "SELECT movement.note_ends((SELECT position FROM movement.watch), '7', \
        '{session}', '{\"\"}', (SELECT array_agg(session_id) FROM movement.quote), '{1}')";
    let written = world.db.psql(
        "engine",
        &["BEGIN", cause, "SET ROLE movement_write", noted, "COMMIT"],
    );
    written.unwrap();
    let forced = [
        "BEGIN",
        cause,
        "UPDATE movement.movement SET state = 'checking', etag = etag + 1 WHERE state = 'received'",
        "UPDATE movement.movement SET state = 'authorised', etag = etag + 1 WHERE state = 'checking'",
        "COMMIT",
    ];
    let refused = world.db.psql("postgres", &forced).unwrap_err();
    assert!(refused.contains("a confirmer has ended"), "{refused}");
}
