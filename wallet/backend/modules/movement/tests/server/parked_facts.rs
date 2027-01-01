// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks that were parked: invented facts with plain SQL, a debit of a network paid twice at
//! the same moment, and a merchant that changes between the price and the payment.

use kit_contract::Module;
use kit_ids::OutsideAccountId;
use movement::{Fault, MovementMandateUse, MovementProof, MovementState, SubmitRequest, op};

use crate::companies::{file, firm, run, seen, signed, submit, sums};
use crate::debits::{asked, by_hand, mandate, quote};

use crate::receiving::{report, setting, statement};
use crate::refusals::restrict;
use crate::reversal::reverse;
use crate::shops::Bench;
use crate::world::{Person, World, key};

const NOW: i64 = i64::MAX / 2;

// Verifies: MOV-030, MOV-032 (S).
#[tokio::test(flavor = "multi_thread")]
async fn invented_arrivals_of_the_role_book_nothing() {
    let (world, alice, engine, _, number) = setting().await;
    let real = statement("r1", "instant_in", 500, &number);
    report(&world, &engine, &real).await.unwrap();
    let journals = world.count("ledger.journal");
    let id = "00000000-0000-7000-8000-0000000000a1";
    let invent = |units: i64, reference: &str| {
        format!(
            "SELECT movement.receive_payment('{id}', '00000000-0000-7000-8000-0000000000a2', \
             (SELECT destination FROM movement.movement LIMIT 1), 'MZZZZZZZZZZZ', 'instant_in', \
             'switch', '{reference}', '', (SELECT party FROM movement.movement LIMIT 1), 'ETB', \
             {units}, 'by hand', 1)"
        )
    };
    let credit = format!("SELECT movement.decide_incoming('{id}', 'credit', NULL)");
    let begin = format!("SELECT movement.step('{id}', 'received', 'checking', NULL, 1)");
    let end = format!("SELECT movement.step('{id}', 'checking', 'completed', NULL, 1)");
    // No amount, less than none, and an end without its journal.
    for (units, statements) in [
        (0, vec![]),
        (-1, vec![]),
        (900, vec![&begin, &credit, &end]),
    ] {
        let made = invent(units, "x1");
        let mut all = vec![made.as_str()];
        all.extend(statements.iter().map(|statement| statement.as_str()));
        assert!(by_hand(&world, &all).is_err(), "{units}");
    }
    // The reference of the real payment cannot be used for another decision or amount.
    let of_real = "(SELECT movement_id FROM movement.incoming LIMIT 1)";
    for again in [
        format!("SELECT movement.decide_incoming({of_real}, 'suspense', 'receiver')"),
        format!("SELECT movement.step({of_real}, 'completed', 'checking', NULL, 1)"),
        "UPDATE movement.movement SET amount = 900".to_owned(),
        "DELETE FROM movement.movement".to_owned(),
    ] {
        let said = by_hand(&world, &[&again]);
        assert!(said.is_err() || said.unwrap().contains('f'), "{again}");
    }
    assert_eq!(world.count("ledger.journal"), journals);
    assert_eq!(world.available(alice.wallet).await, 1_500);
}

async fn debit(
    world: &World,
    payer: &Person,
    to: OutsideAccountId,
    of: kit_ids::MandateId,
) -> Result<SubmitRequest, Fault> {
    let quoted = quote(world, asked(payer, to, 1_000, "d-1", Some(of))).await?;
    Ok(SubmitRequest {
        quote_id: quoted.quote_id,
        proofs: vec![MovementProof::Mandate(MovementMandateUse {
            mandate_id: of,
            execution: 1,
            order: None,
        })],
        confirm_duplicate: true,
        note_ref: None,
    })
}

// Verifies: PMT-081 (C, F).
#[tokio::test(flavor = "multi_thread")]
async fn one_debit_of_a_network_is_paid_once_from_all_sides_and_stops() {
    for nth in 0..6 {
        let world = World::new().await;
        let alice = world.person(1_000_000).await;
        let payee = world.payee(&alice);
        let (one, two) = (
            mandate(&world, Module::Payments, &alice, payee)
                .await
                .unwrap(),
            mandate(&world, Module::Payments, &alice, payee)
                .await
                .unwrap(),
        );
        let first = debit(&world, &alice, payee, one).await.unwrap();
        let second = debit(&world, &alice, payee, two).await.unwrap();
        let send = async |request: &SubmitRequest| {
            let admitted = crate::mandates::module::<op::Submit>(&world, Module::Payments, None);
            let context = &mut world.context();
            let done = world.engine.submit(context, &admitted, request.clone());
            done.await.map(|done| done.movement.state)
        };
        world.engine.stop_at(nth);
        let done = tokio::join!(send(&first), send(&second), send(&first));
        world.engine.stop_at(0);
        let _ = world.engine.resume(&mut world.context(), NOW, 10).await;
        let used = "SELECT count(*) FROM movement.debit_used WHERE reference = 'd-1'";
        assert_eq!(world.db.ask(used).trim(), "1", "{nth}: {done:?}");
        let open = "movement.movement WHERE state NOT IN ('refused', 'cancelled', 'expired')";
        assert_eq!(world.count(open), "1", "{nth}: {done:?}");
        let kept = 1_000_000 - world.available(alice.wallet).await;
        assert!((1_000..2_000).contains(&kept), "{nth}: {kept}");
    }
}

// Verifies: MOV-044, MOV-013 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_merchant_that_changes_after_the_price_is_not_paid() {
    let bench = Bench::refunding().await;
    let world = &bench.world;
    let payer = world.person(100_000).await;
    let (id, _) = bench.merchant().await;
    let (_, other) = bench.merchant().await;
    let changes: [&dyn Fn(&mut movement::Merchant); 3] = [
        &|shop| shop.active = false,
        &|shop| shop.wallet = other.wallet,
        &|shop| shop.party = other.party,
    ];
    for change in changes {
        let quoted = bench
            .quote(&payer, Bench::payment(&payer, id, 1_000))
            .await
            .unwrap();
        let was = bench.shop(id);
        let mut now = was;
        change(&mut now);
        bench.put_shop(now);
        let done = world.submit(&payer, &quoted, key(world.next()), true).await;
        let paid = done.is_ok_and(|done| done.state == MovementState::Completed);
        assert!(!paid, "{now:?}");
        bench.put_shop(was);
        assert_eq!(world.available(payer.wallet).await, 100_000);
        assert_eq!(world.available(other.wallet).await, 0);
    }
}

// Verifies: MOV-080, MOV-081 (C).
#[tokio::test(flavor = "multi_thread")]
async fn one_file_submitted_at_the_same_moment_is_one_container() {
    let world = World::new().await;
    let firm = firm(&world, 1_000_000).await;
    let to = world.person(0).await;
    let file = file(&world, &firm, &[(&to, 1_000), (&to, 2_000)]);
    let request = signed(&world, file, &[&firm.users[0], &firm.users[1]]);
    let id = request.container_id;
    let mut job = world.context();
    let done = tokio::join!(
        submit(&world, request.clone()),
        submit(&world, request.clone()),
        submit(&world, request.clone()),
        world.engine.resume(&mut job, NOW, 10),
    );
    assert!(
        done.0.is_ok() || done.1.is_ok() || done.2.is_ok(),
        "{done:?}"
    );
    tokio::join!(run(&world), run(&world), run(&world));
    let container = seen(&world, id).await.container;
    assert_eq!(sums(&container), [(MovementState::Completed, 2, 3_000)]);
    assert_eq!(world.available(to.wallet).await, 3_000);
    assert_eq!(world.count("movement.container"), "1");
    assert_eq!(world.count("movement.movement"), "3");
}

// Verifies: MOV-032, MOV-061 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_receiver_blocked_before_the_booking_loses_nothing() {
    let (world, alice, engine, _, number) = setting().await;
    let said = statement("b1", "instant_in", 500, &number);
    engine.stop_at(1);
    assert!(report(&world, &engine, &said).await.is_err());
    engine.stop_at(0);
    restrict(
        &world,
        alice.wallet,
        wallets::WalletRestrictionSide::Incoming,
    )
    .await;
    for _ in 0..2 {
        let _ = engine.resume(&mut world.context(), NOW, 10).await;
    }
    let stands = report(&world, &engine, &said).await.unwrap().standing;
    // The money waits for a person; the blocked wallet has none of it and it is not lost.
    assert_eq!(stands.state, MovementState::Held);
    let aside = "SELECT sum(l.amount) FROM ledger.line AS l \
        JOIN ledger.account AS a ON a.id = l.account_id \
        WHERE a.code = '2900' AND l.side = 'credit'";
    assert_eq!(world.db.ask(aside), "500");
}

// Verifies: MOV-042, MOV-044 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_and_a_reversal_at_once_give_back_no_more_than_was_paid() {
    for round in 0..3 {
        let bench = Bench::refunding().await;
        let world = &bench.world;
        let payer = world.person(100_000).await;
        let (id, shop) = bench.merchant().await;
        let paid = bench.send(&payer, Bench::payment(&payer, id, 10_000));
        let paid = paid.await.unwrap();
        world.fund(shop.wallet, 50_000).await;
        let had = world.available(shop.wallet).await;
        let got = paid.received.minor_units();
        let of = paid.movement_id;
        let done = tokio::join!(
            bench.send(&shop, Bench::refund(&shop, of, got)),
            reverse(world, of, true, 901 + round, None),
            bench.send(&shop, Bench::refund(&shop, of, 100)),
        );
        let left = had - world.available(shop.wallet).await;
        assert!((0..=got).contains(&left), "{left}: {done:?}");
        assert!(world.available(payer.wallet).await <= 100_000, "{done:?}");
        let sum = "SELECT count(*) FROM movement.given_back WHERE given > got";
        assert_eq!(world.db.ask(sum), "0");
    }
}
