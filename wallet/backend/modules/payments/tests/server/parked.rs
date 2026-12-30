// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks that were parked: an end in the same moment as the run or as the set-up.

use kit_contract::{Caller, Wire as _};
use kit_ids::PartyId;
use kit_money::{Currency, Money};
use payments::{BillFound, CancelAutoPayRequest, PaymentApi, PaymentBillerState, op};
use serde_json::json;

use crate::auto::{ACCOUNT, at, events, notice, run, run_state, sends, set, set_up};
use crate::bills::{bill, set_bill};
use crate::catalogue::stop;
use crate::world::World;

/// One sending is one submitted run; without one nothing says that it was paid.
fn agree(world: &World) {
    let submitted = "SELECT count(*) FROM payment.auto_run WHERE state IN ('submitted', 'paid')";
    assert_eq!(world.db.ask(submitted), sends(world).to_string());
    assert!(sends(world) <= 1);
}

async fn due() -> (World, String, PartyId) {
    let (world, _, saved) = set_up().await;
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    at(&world, "2026-12-04", 600);
    let party = world.db.ask("SELECT party_id FROM payment.auto_pay");
    let party = PartyId::parse(&party).unwrap();
    (world, saved, party)
}

/// Whatever ended the automatic payment, no later pass of the job pays.
async fn stays_ended(world: &World) {
    agree(world);
    let before = sends(world);
    run(world).await;
    run(world).await;
    assert_eq!(sends(world), before);
    agree(world);
}

// Verifies: PMT-048 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_block_or_an_end_beside_the_run_leaves_one_payment_or_none() {
    for wait in 0..4_u64 {
        let (world, _, party) = due().await;
        let mut ctx = world.context();
        let stop = async {
            tokio::time::sleep(core::time::Duration::from_millis(wait * 5)).await;
            let stopped = world.module.party_status_changed(&mut ctx, party, false);
            stopped.await
        };
        let done = tokio::join!(run(&world), stop);
        done.1.unwrap();
        stays_ended(&world).await;

        let (world, saved, _) = due().await;
        let mut ctx = world.context();
        let admitted = world.call::<op::CancelAutoPay>(Caller::Customer);
        let request = CancelAutoPayRequest::accept(json!({"savedId": saved})).unwrap();
        let cancel = async {
            tokio::time::sleep(core::time::Duration::from_millis(wait * 5)).await;
            let ended = world.module.cancel_auto_pay(&mut ctx, &admitted, request);
            ended.await
        };
        let done = tokio::join!(run(&world), cancel);
        done.1.unwrap();
        stays_ended(&world).await;
    }
}

// Verifies: PMT-049 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_closing_beside_the_confirmation_leaves_no_mandate_in_force() {
    for wait in 0..5_u64 {
        let (world, saved, party) = due().await;
        let mut ctx = world.context();
        let close = async {
            tokio::time::sleep(core::time::Duration::from_millis(wait * 4)).await;
            world.module.close_party(&mut ctx, party).await
        };
        let (changed, closed) = tokio::join!(set(&world, 7, &saved, 2_000), close);
        closed.unwrap();
        let mut ctx = world.context();
        world.module.end_mandates(&mut ctx, 100).await.unwrap();
        let living = "SELECT count(*) FROM payment.auto_pay WHERE state <> 'cancelled'";
        assert_eq!(world.db.ask(living), "0", "{changed:?}");
        // What movement was told to end holds every mandate that the row does not name as ended.
        let named = world.db.ask("SELECT mandate_id FROM payment.auto_pay");
        let ended = world.stub.set(|s| s.ended.clone());
        assert!(
            ended.iter().any(|one| format!("{one:?}").contains(&named)),
            "{named} {ended:?}"
        );
        run(&world).await;
        assert_eq!(sends(&world), 0);
    }
}

// Verifies: PMT-044 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_charges_of_an_automatic_payment_stay_within_its_limit() {
    // The bill is 500 and the limit 1,000.
    for (charge, paid) in [(500, 1), (501, 0), (i64::MAX - 500, 0)] {
        let (world, _, _) = due().await;
        world.stub.set(|s| s.run_charge = charge);
        run(&world).await;
        assert_eq!(sends(&world), paid, "{charge}");
        agree(&world);
        if paid == 0 {
            assert!(run_state(&world).contains("above_limit"), "{charge}");
            // It is told, and a later quote without charges changes nothing.
            assert_eq!(events(&world, "payment.autoPayFailed"), "1");
            world.stub.set(|s| s.run_charge = 0);
            stays_ended(&world).await;
        }
    }
}

// Verifies: PMT-002, PMT-045 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_biller_that_is_stopped_or_changes_the_bill_before_the_run_gets_nothing() {
    let (world, biller, _) = set_up().await;
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    stop(&world, &biller, PaymentBillerState::Stopped).await;
    at(&world, "2026-12-04", 600);
    run(&world).await;
    assert_eq!(sends(&world), 0);
    assert!(run_state(&world).contains("biller_stopped"));
    stays_ended(&world).await;
    // Between the notice and the run the biller says something else.
    let mut foreign = bill(ACCOUNT, Some("a"), 500);
    foreign.amount_due = Money::new(Currency::parse("XAF").unwrap(), 500);
    let mut other = bill(ACCOUNT, Some("a"), 500);
    other.reference = "account=99999999".to_owned();
    let mut twisted = vec![foreign, other];
    for units in [-500, 0, i64::MAX] {
        twisted.push(bill(ACCOUNT, Some("a"), units));
    }
    twisted.push(bill(ACCOUNT, Some("b"), 500));
    for (nth, said) in twisted.into_iter().enumerate() {
        let (world, _, _) = due().await;
        set_bill(&world, ACCOUNT, BillFound::Due(said));
        run(&world).await;
        run(&world).await;
        assert_eq!(sends(&world), 0, "{nth}");
        agree(&world);
    }
}
