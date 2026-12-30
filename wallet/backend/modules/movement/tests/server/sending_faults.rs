// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money sent out under attack: stops at every boundary, random answers and losses, writes of
//! the module's own role, statements and the decision of the staff.

use kit_contract::{Admitted, Call, Code, PersonalText, Principal, Signed};
use kit_db::Cause;
use kit_ids::{CellId, Instant, MovementId, StaffId};
use movement::{
    Class, Fault, MovementApi, MovementResult, MovementStanding, MovementState,
    ReportResultRequest, ResolveRequest, op,
};

use crate::sea::{BANK, Say, answer, uuid};
use crate::world::{CELL, World, code, key};

/// `movement.ReportResult` of a connector with this statement.
pub(crate) async fn report(
    world: &World,
    movement_id: MovementId,
    connector: &str,
    statement: &str,
) -> Result<MovementStanding, String> {
    let principal = Principal::connector(CellId::parse(CELL).unwrap(), connector);
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline).with_key(key(world.next()));
    let admitted = Admitted::<op::ReportResult>::check(&call).unwrap();
    let request = ReportResultRequest {
        movement_id,
        result: MovementResult::Confirmed,
        amount: None,
        last: true,
        reason_code: None,
        network_ref: None,
        statement: Some(kit_contract::Base64::parse(statement).unwrap()),
    };
    world
        .context()
        .transaction(Cause::operation("movement.ReportResult"), async |tx| {
            let told = world
                .engine
                .report_result(tx, &admitted, request.clone())
                .await;
            Ok::<_, kit_db::DbError>(told.map(|told| told.standing).map_err(|e| format!("{e:?}")))
        })
        .await
        .unwrap()
}

/// `movement.Resolve` of one or two persons of the staff.
pub(crate) async fn resolve(
    world: &World,
    id: MovementId,
    two: bool,
    reference: &str,
) -> Result<(), String> {
    let staff = || StaffId::new(&*world.clock, &*world.random);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let mut signed = Signed::proven(staff(), [code("wallet.movement.resolve")])
        .with_reason(PersonalText::new("the bank has told".to_owned()));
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
    let call = Call::new(principal, deadline).with_key(key(world.next()));
    let admitted = Admitted::<op::Resolve>::check(&call).map_err(|e| format!("{e:?}"))?;
    let request = ResolveRequest {
        movement_id: id,
        result: MovementResult::Confirmed,
        evidence: vec![Code::parse(reference).unwrap()],
        network_ref: None,
        reason_code: code("bank_statement"),
    };
    world
        .context()
        .transaction(Cause::operation("movement.Resolve"), async |tx| {
            let done = world.engine.resolve(tx, &admitted, request.clone()).await;
            Ok::<_, kit_db::DbError>(done.map(|_| ()).map_err(|e| format!("{e:?}")))
        })
        .await
        .unwrap()
}

/// What holds at the end of every story of money sent out.
pub(crate) fn settled(world: &World) {
    for wrong in [
        "SELECT coalesce(sum(CASE WHEN side = 'debit' THEN amount ELSE -amount END), 0) \
         FROM ledger.line",
        "SELECT count(*) FROM movement.movement AS m JOIN ledger.hold AS h ON h.id = m.hold_id \
         WHERE (h.state = 'active') <> (m.state IN ('authorised', 'dispatched', 'pending'))",
        "SELECT count(*) FROM movement.movement AS m WHERE (m.state = 'completed') <> \
         ((SELECT count(*) FROM ledger.journal AS j WHERE j.movement_id = m.id) = 1)",
        "SELECT count(*) FROM ledger.journal AS j WHERE j.movement_id IN (SELECT movement_id \
         FROM ledger.journal GROUP BY movement_id HAVING count(*) > 1) \
         AND j.movement_id IN (SELECT id FROM movement.movement)",
    ] {
        assert_eq!(world.number(wrong), 0, "{wrong}");
    }
}

// Verifies: MOV-012, MOV-020, MOV-021, MOV-022, MOV-061, MOV-062 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_every_boundary_never_sends_twice_and_never_loses_the_reservation() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let sea = &world.outside.sea;
    for ends in [Class::Done, Class::Refused] {
        let mut boundaries = 0;
        for nth in 1.. {
            world.at("2026-03-10T09:00:00.000Z");
            let to = world.payee(&alice);
            let quote = world.quote_out(&alice, to, 1_000).await.unwrap();
            let intent = key(world.next());
            sea.send_says.lock().unwrap().push_back(Say::Is(ends));
            world.engine.stop_at(nth);
            let first = world.submit(&alice, &quote, intent.clone(), true).await;
            world.engine.stop_at(0);
            sea.send_says.lock().unwrap().clear();
            settled(&world);
            // Started again: the job finds what is left and only asks.
            for minute in ["09:00", "09:04", "09:09"] {
                world.at(&format!("2026-03-10T{minute}:30.000Z"));
                sea.ask_says.lock().unwrap().extend([Say::Is(ends)]);
                world.work().await;
                sea.ask_says.lock().unwrap().clear();
                settled(&world);
            }
            let done = world.submit(&alice, &quote, intent, true).await.unwrap();
            let left = sea
                .sent
                .lock()
                .unwrap()
                .iter()
                .filter(|sent| sent.0 == done.movement_id)
                .count();
            assert!(left <= 1, "boundary {nth}: sent {left} times");
            // Recorded but never received: the proof of "not known" frees the money.
            let wanted = match ends {
                Class::Done if left == 1 => MovementState::Completed,
                _ => MovementState::Failed,
            };
            assert_eq!(done.state, wanted, "boundary {nth}");
            if !matches!(first, Err(Fault::Stopped | Fault::Unsettled(..))) {
                break;
            }
            boundaries = nth;
        }
        assert!(boundaries >= 8, "{boundaries}");
    }
    settled(&world);
}

// Verifies: MOV-020 to MOV-024, MOV-027, MOV-029 (P).
#[tokio::test(flavor = "multi_thread")]
async fn after_random_answers_losses_and_stops_each_is_paid_once_or_not_at_all() {
    let world = World::new().await;
    let sea = &world.outside.sea;
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut draw = |of: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % of
    };
    let says = |nth: u64| {
        let class = [Class::Done, Class::Refused, Class::Accepted, Class::Unknown];
        match nth {
            0..4 => Say::Is(class[usize::try_from(nth).unwrap()]),
            4 => Say::OtherKey(Class::Done),
            5 => Say::OtherAmount(Class::Refused),
            _ => Say::Silence,
        }
    };
    *sea.until.lock().unwrap() = "2026-03-10T09:45:00.000Z";
    let people = [world.person(1_000_000).await, world.person(1_000_000).await];
    for nth in 0..24 {
        world.at("2026-03-10T09:00:00.000Z");
        let who = &people[nth % 2];
        let to = world.payee(who);
        let quote = world.quote_out(who, to, 1_000 + i64::try_from(nth).unwrap());
        let quote = quote.await.unwrap();
        sea.send_says.lock().unwrap().push_back(says(draw(7)));
        world.engine.stop_at(u32::try_from(draw(14)).unwrap());
        // A stop leaves no answer; the movement is found by the job.
        drop(world.submit(who, &quote, key(world.next()), true).await);
        world.engine.stop_at(0);
        sea.send_says.lock().unwrap().clear();
        settled(&world);
    }
    for minute in 1..60 {
        world.at(&format!("2026-03-10T09:{minute:02}:00.000Z"));
        let answer = if minute < 30 {
            says(draw(7))
        } else {
            Say::Is(Class::Done)
        };
        sea.ask_says.lock().unwrap().extend([answer; 3]);
        world.engine.stop_at(u32::try_from(draw(30)).unwrap());
        let _ = world
            .engine
            .resume(&mut world.context(), i64::MAX / 2, 50)
            .await;
        world.engine.stop_at(0);
        sea.ask_says.lock().unwrap().clear();
        settled(&world);
    }
    world.work().await;
    let open = "SELECT count(*) FROM movement.movement WHERE state NOT IN ('completed', 'failed')";
    let states = world.db.ask(
        "SELECT state || ':' || count(*) FROM movement.movement GROUP BY state ORDER BY state",
    );
    assert_eq!(world.number(open), 0, "{states}");
    let sent = sea.sent.lock().unwrap().clone();
    let mut once: Vec<_> = sent.iter().map(|one| one.0.to_bytes()).collect();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), sent.len(), "nothing leaves twice");
    // Each customer has paid exactly the completed totals.
    for who in &people {
        let paid = format!(
            "SELECT coalesce(sum(total), 0)::bigint FROM movement.movement \
             WHERE state = 'completed' AND party = '{}'",
            who.party
        );
        assert_eq!(
            world.available(who.wallet).await,
            1_000_000 - world.number(&paid)
        );
    }
}

// Verifies: MOV-016, MOV-020, MOV-022, MOV-025 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_role_of_the_module_writes_no_verdict_final_state_or_second_request() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = world.send_out(&alice, 10_000).await;
    let id = uuid(sent.movement_id);
    let engine = |sql: &str| world.db.psql("engine", &["SET ROLE movement_write", sql]);
    for write in [
        format!(
            "INSERT INTO movement.verdict (movement_id, done, source, proof, at_ms) \
                 VALUES ('{id}', true, 'answer', decode(repeat('00', 32), 'hex'), 1)"
        ),
        format!("UPDATE movement.movement SET state = 'completed' WHERE id = '{id}'"),
        format!("DELETE FROM movement.sent WHERE movement_id = '{id}'"),
        format!("UPDATE movement.enquiry SET accepted = false WHERE movement_id = '{id}'"),
    ] {
        assert!(
            engine(&write).unwrap_err().contains("permission denied"),
            "{write}"
        );
    }
    for state in ["completed", "failed"] {
        let reason = if state == "failed" {
            "'WLT-1110'"
        } else {
            "NULL"
        };
        let step = format!("SELECT movement.step('{id}', 'pending', '{state}', {reason}, 1)");
        let refused = engine(&step).unwrap_err();
        assert!(
            refused.contains("verdict") || refused.contains("kit"),
            "{refused}"
        );
    }
    let again = format!(
        "SELECT movement.send(ARRAY['{id}', gen_random_uuid(), gen_random_uuid(), \
         gen_random_uuid()]::uuid[], 'bank-2', 'only_route', ARRAY[9, 1, 1, 86400000, 1])"
    );
    assert!(
        !engine(&again).is_ok_and(|said| said.trim() == "t"),
        "{again}"
    );
    assert_eq!(world.count("movement.sent"), "1");
    assert_eq!(world.state_of(&sent), "pending");
}

// Verifies: MOV-025, MOV-024, MOV-027 (I).
#[tokio::test(flavor = "multi_thread")]
async fn statements_and_two_persons_of_the_staff_settle_only_with_proof() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sea = &world.outside.sea;
    let first = world.send_out(&alice, 10_000).await;
    let second = world.send_out(&alice, 20_000).await;
    let paper = |nth: usize, amount: i64, movement: MovementId| {
        let request = movement::Request {
            movement,
            connector: BANK,
            request_key: sea.sent.lock().unwrap()[nth].1,
        };
        answer(Say::Is(Class::Done), request, amount).unwrap()
    };
    let papers = [
        ("line-1", paper(0, 10_000, first.movement_id)),
        ("line-wrong", paper(1, 1, second.movement_id)),
        ("b25l", paper(1, 20_000, second.movement_id)),
    ];
    for (name, found) in papers {
        sea.papers.lock().unwrap().insert(name.to_owned(), found);
    }
    let id = first.movement_id;
    assert!(
        resolve(&world, id, true, "line-1").await.is_err(),
        "not old enough"
    );
    world.at("2026-03-10T09:16:00.000Z");
    assert!(
        resolve(&world, id, false, "line-1").await.is_err(),
        "one person"
    );
    assert!(resolve(&world, id, true, "no-such-line").await.is_err());
    assert!(
        resolve(&world, id, true, "line-wrong").await.is_err(),
        "of another request"
    );
    resolve(&world, id, true, "line-1").await.unwrap();
    assert!(resolve(&world, id, true, "line-1").await.is_err(), "once");
    // A genuine statement of a connector that does not carry the request tells it nothing.
    let mut other = paper(1, 20_000, second.movement_id);
    "bank-2".clone_into(&mut other.connector);
    sea.papers.lock().unwrap().insert("b3Ro".to_owned(), other);
    assert!(
        report(&world, second.movement_id, "bank-2", "b3Ro")
            .await
            .is_err()
    );
    // A statement of another connector is not believed.
    assert!(
        report(&world, second.movement_id, "bank-2", "b25l")
            .await
            .is_err()
    );
    assert!(
        report(&world, second.movement_id, BANK, "bm9uZQ==")
            .await
            .is_err()
    );
    report(&world, second.movement_id, BANK, "b25l")
        .await
        .unwrap();
    report(&world, second.movement_id, BANK, "b25l")
        .await
        .unwrap();
    world.work().await;
    assert_eq!(world.state_of(&first), "completed");
    assert_eq!(world.state_of(&second), "completed");
    assert_eq!(world.count("movement.verdict"), "2");
    settled(&world);
}
