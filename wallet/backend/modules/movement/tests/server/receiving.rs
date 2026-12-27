// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money received (`movement.ReceivePayment`): a signed statement, one movement for each
//! reference, and money that nobody can use where the receiver cannot take it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kit_contract::{Admitted, Base64, Call, Principal};
use kit_db::{DbError, Tx, Work};
use kit_ids::{CellId, Instant};
use movement::{
    Arrival, ArrivalCase, Arrivals, Engine, Fault, MovementState, Named, ReceivePaymentRequest,
    ReceivePaymentResponse, op,
};

use crate::outside::rules_with;
use crate::world::{CELL, Person, World, key, money};

const CONNECTOR: &str = "switch";

/// The connector and the register of numbers, as the composing program gives them.
#[derive(Default)]
pub(crate) struct Door {
    numbers: Mutex<BTreeMap<String, Named>>,
    pub(crate) cases: Mutex<Vec<&'static str>>,
}

impl Arrivals for Door {
    /// `signed|connector|reference|type|units|number|reject`, in base64 letters only.
    fn read(&self, _: &str, statement: &str) -> Option<Arrival> {
        let mut parts = statement.split('/');
        if parts.next()? != "signed" {
            return None;
        }
        Some(Arrival {
            connector: parts.next()?.to_owned(),
            network_ref: parts.next()?.to_owned(),
            movement_type: parts.next()?.replace('+', "_"),
            amount: money(parts.next()?.parse().ok()?),
            to: parts.next()?.to_owned(),
            may_reject: parts.next()? == "reject",
        })
    }

    fn named<'t>(&'t self, _: &'t mut Tx<'_>, number: &'t str) -> Work<'t, Option<Named>, DbError> {
        let found = self.numbers.lock().unwrap().get(number).copied();
        Box::pin(async move { Ok(found) })
    }

    fn open_case<'t>(&'t self, _: &'t mut Tx<'_>, case: ArrivalCase) -> Work<'t, (), DbError> {
        self.cases.lock().unwrap().push(case.why);
        Box::pin(async { Ok(()) })
    }
}

async fn setting() -> (World, Person, Engine, Arc<Door>, String) {
    let world = World::new().await;
    for of_account in ["1100", "1120", "1200", "2900", "2600"] {
        world.open_account(of_account).await;
    }
    let [paying, _] = rules_with(500, 100_000_000, Some(100_000));
    let mut kept = world.outside.rules.lock().unwrap().clone();
    for movement_type in ["instant_in", "remit_in", "bank_transfer_in"] {
        kept.insert(movement_type, paying.clone());
    }
    *world.outside.rules.lock().unwrap() = kept;
    let alice = world.person(1_000).await;
    let number = world.wallet_number(alice.wallet);
    let door = Arc::new(Door::default());
    door.numbers.lock().unwrap().insert(
        number.clone(),
        Named {
            wallet: alice.wallet,
            closed: false,
        },
    );
    let engine = world.engine.clone().with_arrivals(door.clone());
    (world, alice, engine, door, number)
}

async fn report(
    world: &World,
    engine: &Engine,
    statement: &str,
) -> Result<ReceivePaymentResponse, Fault> {
    let principal = Principal::connector(CellId::parse(CELL).unwrap(), CONNECTOR);
    // Base64 text comes in groups of four.
    let mut signed = format!("{statement}/");
    while signed.len() % 4 != 0 {
        signed.push('x');
    }
    let request = ReceivePaymentRequest {
        statement: Base64::parse(&signed).unwrap(),
    };
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline).with_key(key(world.next()));
    let admitted = Admitted::<op::ReceivePayment>::check(&call).unwrap();
    let mut context = world.context();
    engine
        .receive_payment(&mut context, &admitted, request)
        .await
}

fn statement(reference: &str, kind: &str, units: i64, to: &str) -> String {
    let kind = kind.replace('_', "+");
    format!("signed/{CONNECTOR}/{reference}/{kind}/{units}/{to}/keep")
}

// Verifies: MOV-030, MOV-031, MOV-034.
// Example: MOV-030/a.
#[tokio::test]
async fn one_reference_is_one_movement_and_one_credit() {
    let (world, alice, engine, door, number) = setting().await;
    let unsigned = format!("forged/{CONNECTOR}/r1/instant+in/500/{number}/keep");
    assert!(report(&world, &engine, &unsigned).await.is_err());
    let foreign = format!("signed/other/r1/instant+in/500/{number}/keep");
    assert!(report(&world, &engine, &foreign).await.is_err());
    assert_eq!(world.available(alice.wallet).await, 1_000);

    let said = statement("r1", "instant_in", 500, &number);
    let first = report(&world, &engine, &said).await.unwrap().standing;
    assert_eq!(first.state, MovementState::Completed);
    let again = report(&world, &engine, &said).await.unwrap().standing;
    let spelled = statement("R1", "instant_in", 500, &number);
    let spelled = report(&world, &engine, &spelled).await.unwrap().standing;
    assert_eq!(again.movement_id, first.movement_id);
    assert_eq!(spelled.movement_id, first.movement_id);
    assert_eq!(world.available(alice.wallet).await, 1_500);
    assert!(door.cases.lock().unwrap().is_empty());

    // Other facts for the same reference are a case and never a booking.
    let other = statement("r1", "instant_in", 900, &number);
    assert!(report(&world, &engine, &other).await.is_err());
    assert_eq!(world.available(alice.wallet).await, 1_500);
    assert_eq!(*door.cases.lock().unwrap(), ["conflict"]);
}

// Verifies: MOV-032, MOV-033.
#[tokio::test]
async fn money_that_the_receiver_cannot_take_is_rejected_or_set_aside() {
    let (world, alice, engine, door, number) = setting().await;
    let said = statement("u1", "instant_in", 500, "000000");
    let set_aside = report(&world, &engine, &said).await.unwrap().standing;
    assert_eq!(set_aside.state, MovementState::Held);
    let again = report(&world, &engine, &said).await.unwrap().standing;
    assert_eq!(again.movement_id, set_aside.movement_id);

    let refusable = format!("signed/{CONNECTOR}/u2/remit+in/500/000000/reject");
    let refused = report(&world, &engine, &refusable).await.unwrap().standing;
    assert_eq!(refused.state, MovementState::Refused);

    let above = statement("u3", "bank_transfer_in", 200_000, &number);
    let above = report(&world, &engine, &above).await.unwrap().standing;
    assert_eq!(above.state, MovementState::Held);

    world
        .outside
        .screen
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let held = statement("u4", "instant_in", 500, &number);
    let held = report(&world, &engine, &held).await.unwrap().standing;
    assert_eq!(held.state, MovementState::Held);
    assert_eq!(world.available(alice.wallet).await, 1_000);
    assert_eq!(
        *door.cases.lock().unwrap(),
        ["receiver", "limit", "screening"]
    );
}

// Verifies: MOV-030.
#[tokio::test]
async fn the_module_cannot_write_the_references_itself() {
    let (world, _, engine, _, number) = setting().await;
    let said = statement("w1", "instant_in", 500, &number);
    report(&world, &engine, &said).await.unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    for change in [
        "DELETE FROM movement.incoming",
        "UPDATE movement.incoming SET network_ref = 'w2'",
        "INSERT INTO movement.incoming_conflict (movement_id, statement_hash, at_ms) SELECT movement_id, statement_hash, 1 \
         FROM movement.incoming",
    ] {
        let role = "SET ROLE movement_write";
        let written = world
            .db
            .psql("engine", &["BEGIN", cause, role, change, "COMMIT"]);
        let refused = written.unwrap_err();
        assert!(refused.contains("denied"), "{change}: {refused}");
    }
}
