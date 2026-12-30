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
use crate::sea::{BANK, Say};
use crate::world::{CELL, Person, World, key, money};
use movement::Class;

pub(crate) const CONNECTOR: &str = "switch";

/// The connector and the register of numbers, as the composing program gives them.
#[derive(Default)]
pub(crate) struct Door {
    /// Every third question finds the wallet closed.
    pub(crate) wavers: std::sync::atomic::AtomicU32,
    pub(crate) numbers: Mutex<BTreeMap<String, Named>>,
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
            connector: parts.next()?.replace('+', "-"),
            network_ref: parts.next()?.to_owned(),
            movement_type: parts.next()?.replace('+', "_"),
            amount: money(parts.next()?.parse().ok()?),
            to: parts.next()?.to_owned(),
            may_reject: parts.next()? == "reject",
            original_ref: parts
                .next()
                .and_then(|part| part.strip_prefix("of+"))
                .map(str::to_owned),
        })
    }

    /// `stated/connector/reference/type/units`, with the same letters.
    fn stated(&self, statement: &str) -> Option<movement::Stated> {
        let mut parts = statement.split('/');
        if parts.next()? != "stated" {
            return None;
        }
        Some(movement::Stated {
            connector: parts.next()?.replace('+', "-"),
            external_ref: parts.next()?.to_owned(),
            movement_type: parts.next()?.replace('+', "_"),
            amount: money(parts.next()?.parse().ok()?),
        })
    }

    fn named<'t>(&'t self, _: &'t mut Tx<'_>, number: &'t str) -> Work<'t, Option<Named>, DbError> {
        let mut found = self.numbers.lock().unwrap().get(number).copied();
        let asked = self.wavers.load(std::sync::atomic::Ordering::SeqCst);
        if let Some(named) = found.as_mut().filter(|_| asked > 0) {
            let asked = self
                .wavers
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            named.closed |= asked.is_multiple_of(3);
        }
        Box::pin(async move { Ok(found) })
    }

    fn open_case<'t>(&'t self, _: &'t mut Tx<'_>, case: ArrivalCase) -> Work<'t, (), DbError> {
        self.cases.lock().unwrap().push(case.why);
        Box::pin(async { Ok(()) })
    }
}

pub(crate) async fn setting() -> (World, Person, Engine, Arc<Door>, String) {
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

pub(crate) async fn report(
    world: &World,
    engine: &Engine,
    statement: &str,
) -> Result<ReceivePaymentResponse, Fault> {
    report_from(world, engine, CONNECTOR, statement).await
}

pub(crate) async fn report_from(
    world: &World,
    engine: &Engine,
    connector: &str,
    statement: &str,
) -> Result<ReceivePaymentResponse, Fault> {
    let principal = Principal::connector(CellId::parse(CELL).unwrap(), connector);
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

pub(crate) fn statement(reference: &str, kind: &str, units: i64, to: &str) -> String {
    let kind = kind.replace('_', "+");
    format!("signed/{CONNECTOR}/{reference}/{kind}/{units}/{to}/keep")
}

// Verifies: MOV-030, MOV-031, MOV-034.
// Example: MOV-030/a (C).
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

// Verifies: MOV-032, MOV-033 (I).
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

// Verifies: MOV-030 (S).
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

/// Alice has sent 10 000 out, and the network took it under `ref1`.
pub(crate) async fn sent_out() -> (World, Person, Engine, Arc<Door>, String, i64) {
    let (world, _, _, door, number) = setting().await;
    let paying = world.outside.rules.lock().unwrap()["instant_in"].clone();
    world.outside.rules.lock().unwrap().insert("return", paying);
    "ref1".clone_into(&mut world.outside.sea.reference.lock().unwrap());
    let engine = world.engine.clone().with_arrivals(door.clone());
    let sender = world.person(100_000).await;
    let sent = world.send_out(&sender, 10_000).await;
    world
        .outside
        .sea
        .ask_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Done));
    world.at("2026-03-10T09:05:00.000Z");
    world.work().await;
    assert_eq!(world.state_of(&sent), "completed");
    door.numbers.lock().unwrap().insert(
        world.wallet_number(sender.wallet),
        Named {
            wallet: sender.wallet,
            closed: false,
        },
    );
    let left = world.available(sender.wallet).await;
    (world, sender, engine, door, number, left)
}

pub(crate) fn returned(reference: &str, units: i64, of: &str) -> String {
    format!("signed/bank+1/{reference}/return/{units}/000000/keep/of+{of}")
}

// Verifies: MOV-045, MOV-044 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_return_goes_to_the_source_once_and_never_above_what_was_sent() {
    let (world, sender, engine, door, _, left) = Box::pin(sent_out()).await;
    let said = returned("b1", 6_000, "ref1");
    let first = report_from(&world, &engine, BANK, &said)
        .await
        .unwrap()
        .standing;
    assert_eq!(first.state, MovementState::Completed);
    let again = report_from(&world, &engine, BANK, &said)
        .await
        .unwrap()
        .standing;
    assert_eq!(again.movement_id, first.movement_id);
    assert_eq!(world.available(sender.wallet).await, left + 6_000);

    // Above the rest, without an original, and from a connector that did not send it.
    for (connector, said) in [
        (BANK, returned("b2", 4_001, "ref1")),
        (BANK, returned("b3", 100, "ref9")),
        (
            CONNECTOR,
            returned("b4", 100, "ref1").replace("bank+1", CONNECTOR),
        ),
    ] {
        let kept = report_from(&world, &engine, connector, &said).await;
        assert_eq!(kept.unwrap().standing.state, MovementState::Held, "{said}");
    }
    assert_eq!(world.available(sender.wallet).await, left + 6_000);
    assert_eq!(
        *door.cases.lock().unwrap(),
        ["above", "receiver", "receiver"]
    );
    let rest = returned("b5", 4_000, "ref1");
    report_from(&world, &engine, BANK, &rest).await.unwrap();
    assert_eq!(world.available(sender.wallet).await, left + 10_000);

    // The role cannot write the sum, nor give back what does not fit or has no original.
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let by_hand = |to: &str, party: &str, of: &str| {
        format!(
            "SELECT movement.receive_payment(\
                 '00000000-0000-7000-8000-0000000000a1', '00000000-0000-7000-8000-0000000000a2', \
                 '{to}', 'MZZZZZZZZZZZ', 'return', '{BANK}', 'x1', '{of}', \
                 '{party}', 'ETB', 1, 'by hand', 1); \
             SELECT movement.link_return('00000000-0000-7000-8000-0000000000a1', '{of}'); \
             SELECT movement.decide_incoming(\
                 '00000000-0000-7000-8000-0000000000a1', 'credit', NULL)"
        )
    };
    let of_sent = |column: &str| {
        world.db.ask(&format!(
            "SELECT {column} FROM movement.movement \
             WHERE id IN (SELECT movement_id FROM movement.sent)"
        ))
    };
    let (wallet, party) = (of_sent("source"), of_sent("party"));
    for (change, why) in [
        (
            "UPDATE movement.given_back SET given = 0".to_owned(),
            "denied",
        ),
        ("DELETE FROM movement.return_of".to_owned(), "denied"),
        (by_hand(&wallet, &party, "ref1"), "given_back_within"),
        (by_hand(&wallet, &party, "ref9"), "without an original"),
    ] {
        let role = "SET ROLE movement_write";
        let written = world
            .db
            .psql("engine", &["BEGIN", cause, role, &change, "COMMIT"]);
        let refused = written.unwrap_err();
        assert!(refused.contains(why), "{change}: {refused}");
    }
    let sum = "SELECT given || '/' || got FROM movement.given_back";
    assert_eq!(world.db.ask(sum), "10000/10000");
}

// Verifies: MOV-045. A closed source wallet: the money waits in 2600 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_return_for_a_closed_wallet_goes_to_the_unclaimed_account() {
    let (world, sender, engine, door, _, left) = Box::pin(sent_out()).await;
    let number = world.wallet_number(sender.wallet);
    door.numbers
        .lock()
        .unwrap()
        .get_mut(&number)
        .unwrap()
        .closed = true;
    let said = returned("c1", 500, "ref1");
    let kept = report_from(&world, &engine, BANK, &said)
        .await
        .unwrap()
        .standing;
    assert_eq!(kept.state, MovementState::Completed);
    assert_eq!(world.available(sender.wallet).await, left);
    assert_eq!(*door.cases.lock().unwrap(), ["closed"]);
    let booked = world.db.ask(
        "SELECT string_agg(a.code || ' ' || l.side, ', ' ORDER BY a.code) FROM ledger.line AS l \
         JOIN ledger.journal AS j ON j.id = l.journal_id \
         JOIN ledger.account AS a ON a.id = l.account_id \
         JOIN movement.return_of AS r ON r.movement_id = j.movement_id",
    );
    assert_eq!(booked, "1100 debit, 2600 credit");
}
