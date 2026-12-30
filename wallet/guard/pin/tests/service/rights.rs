// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database itself refuses to the role of the module.

use crate::world::{PINS, Phone, World, party};

const PIN: &str = PINS[0];
const WRONG: &str = PINS[1];

/// The statement is refused and nothing changes.
async fn refused(client: &tokio_postgres::Client, sql: &str) {
    let answer = client.batch_execute(sql).await;
    assert!(answer.is_err(), "allowed: {sql}");
}

// Verifies: IDN-006, IDN-012.
#[tokio::test(flavor = "multi_thread")]
async fn the_role_of_the_module_cannot_lower_a_count_or_delete_a_record() {
    let world = World::new().await;
    let (person, phone) = (party(1), Phone::new(1));
    world.register(&person, &phone, PIN).await;
    let module = world.db.as_module().await;
    for _ in 0..2 {
        world.guess(&person, &phone, WRONG).await.unwrap_err();
    }
    for sql in [
        "UPDATE pin.verifier SET tries = 0",
        "UPDATE pin.verifier SET tries = tries - 1",
        "UPDATE pin.verifier SET tries = 0, round = round + 1",
        "UPDATE pin.verifier SET pin_set = pin_set - interval '1 day'",
        "UPDATE pin.verifier SET party_id = party_id",
        "DELETE FROM pin.verifier",
        "TRUNCATE pin.verifier",
        "UPDATE pin.answer SET matched = true WHERE matched IS FALSE",
        "DELETE FROM pin.answer WHERE matched IS FALSE",
        "UPDATE pin.one_time_number SET used_by = NULL WHERE used_by IS NOT NULL",
        "DELETE FROM pin.used_proof",
        "DELETE FROM pin.signal",
        "SELECT * FROM pin.signal",
        "DELETE FROM pin.known_phone",
        "DELETE FROM pin.recovery",
        "DELETE FROM pin.report",
        "DELETE FROM pin.entry",
        "DELETE FROM pin.stop",
        "DELETE FROM pin.staff_list",
        "DELETE FROM pin.setting",
        "UPDATE pin.stop SET action = 'lift'",
        "UPDATE pin.staff_key SET rights = '{}'",
        "INSERT INTO pin.staff_list (n, payload_hash) VALUES (7, decode(repeat('00', 32), 'hex'))",
        "ALTER TABLE pin.verifier DISABLE TRIGGER ALL",
    ] {
        refused(&module, sql).await;
    }
    assert_eq!(world.tries(&person).await, 2);

    // Cleaning leaves the attempts of the present count.
    world.clock.pass(8 * 24 * 3_600_000);
    world.service.clean().await.unwrap();
    let wrong = "SELECT count(*) FROM pin.answer WHERE matched IS FALSE";
    assert_eq!(world.db.count(wrong).await, 2);
    world.guess(&person, &phone, PIN).await.unwrap();
    world.clock.pass(8 * 24 * 3_600_000);
    world.service.clean().await.unwrap();
    assert_eq!(world.db.count(wrong).await, 0);
    world.assert_no_pin();
}

// Verifies: IDN-006.
#[tokio::test(flavor = "multi_thread")]
async fn one_attempt_in_flight_is_taken_back_once_at_most() {
    let world = World::new().await;
    let (person, phone) = (party(1), Phone::new(1));
    world.register(&person, &phone, PIN).await;
    world.guess(&person, &phone, WRONG).await.unwrap_err();
    // A stop after the count leaves the second attempt in flight.
    world
        .db
        .run(
            "CREATE FUNCTION public.stop_here() RETURNS trigger LANGUAGE plpgsql \
             AS $$ BEGIN RAISE EXCEPTION 'stopped'; END $$; \
             CREATE TRIGGER stop_here BEFORE UPDATE ON pin.answer FOR EACH ROW \
             WHEN (NEW.matched IS NOT NULL) EXECUTE FUNCTION public.stop_here()",
        )
        .await;
    world.guess(&person, &phone, WRONG).await.unwrap_err();
    assert_eq!(world.tries(&person).await, 2);
    let module = world.db.as_module().await;
    let lower = "UPDATE pin.verifier SET tries = tries - 1";
    module.batch_execute(lower).await.unwrap();
    refused(&module, lower).await;
    refused(&module, "DELETE FROM pin.answer WHERE state = 'counted'").await;
    assert_eq!(world.tries(&person).await, 1);
}
