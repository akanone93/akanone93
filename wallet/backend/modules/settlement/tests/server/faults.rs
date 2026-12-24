// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Answers of `movement` and of the ledger that must not be believed, and the ones that must.

use std::sync::Arc;

use kit_contract::Caller;
use settlement::SettlementBatchDecision::Release;
use settlement::*;

use crate::database::owner;
use crate::world::{MERCHANT, PARTY, World, admitted, agreement, fresh_movement, line};
use crate::{approve, state};

/// An approved batch of this amount, not yet submitted.
pub(crate) async fn released(world: &World, amount: i64) -> String {
    world.parts.state().lines = vec![line(1, amount, 0, 0)];
    let id = world.cut().await.unwrap();
    assert!(approve(world, &id, 1, Release).await);
    id
}

pub(crate) async fn resume(world: &World) {
    world.module.resume(&mut world.context()).await.unwrap();
}

pub(crate) fn events(world: &World, name: &str) -> String {
    world.ask(&format!(
        "SELECT count(*) FROM settlement.kit_outbox WHERE kind LIKE '%{name}%'"
    ))
}

pub(crate) async fn set_account(world: &World, id: &str, key: u32) -> bool {
    let request = SetPayoutAccountRequest {
        counterparty: kit_contract::Code::parse(MERCHANT).unwrap(),
        party_id: kit_ids::PartyId::parse(PARTY).unwrap(),
        account_id: kit_ids::OutsideAccountId::parse(id).unwrap(),
        confirmation: crate::rows::confirmation(),
    };
    let call = admitted::<op::SetPayoutAccount>(Caller::System, key);
    let mut context = world.context();
    let done = world
        .module
        .set_payout_account(&mut context, &call, request)
        .await;
    done.is_ok()
}

// Verifies: STL-025, STL-022.
#[tokio::test]
async fn a_return_that_comes_before_the_first_enquiry_ends_the_batch_as_returned() {
    let world = World::agreed(100, 0).await;
    let id = released(&world, 800_000).await;
    world.parts.state().lose_answer = true;
    resume(&world).await;
    assert_eq!(state(&world, &id), "paying");
    let back = Payment::Returned {
        movement_id: fresh_movement(),
    };
    world.parts.state().script.push_back(back);
    resume(&world).await;
    assert_eq!(state(&world, &id), "paid");
    let row = "SELECT outcome, returned_at IS NOT NULL FROM settlement.payout";
    assert_eq!(world.ask(row), "completed|t");
    assert_eq!(events(&world, "batchPaid"), "1");
    assert_eq!(events(&world, "batchFailed"), "1");
}

// Verifies: STL-022, STL-023.
#[tokio::test]
async fn only_an_answer_about_the_stored_movement_is_believed() {
    let world = World::agreed(100, 0).await;
    let id = released(&world, 800_000).await;
    let (ours, other) = (fresh_movement(), fresh_movement());
    let pending = |movement_id: &String| Payment::Pending {
        movement_id: movement_id.clone(),
    };
    let garbage = pending(&"mov_nonsense".to_owned());
    world.parts.state().script.push_back(garbage);
    resume(&world).await;
    let movement = "SELECT coalesce(movement_id, '') FROM settlement.payout";
    assert_eq!(world.ask(movement), "");
    world.parts.state().script.push_back(pending(&ours));
    resume(&world).await;
    let failed = |movement_id: Option<String>| Payment::Failed {
        movement_id,
        reason: "refused_by_bank".to_owned(),
    };
    let lies = [
        failed(Some(other.clone())),
        failed(None),
        pending(&other),
        Payment::Completed {
            movement_id: other.clone(),
            amount: 800_000,
        },
        Payment::Completed {
            movement_id: ours.clone(),
            amount: 799_999,
        },
        Payment::Returned { movement_id: other },
    ];
    for lie in lies {
        world.parts.state().script.push_back(lie);
        resume(&world).await;
        assert_eq!(state(&world, &id), "paying");
        assert_eq!(world.ask(movement), ours);
    }
    let done = Payment::Completed {
        movement_id: ours,
        amount: 800_000,
    };
    world.parts.state().script.push_back(done);
    resume(&world).await;
    assert_eq!(state(&world, &id), "paid");
    assert_eq!(events(&world, "batchPaid"), "1");
}

// Verifies: STL-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_answer_to_an_earlier_attempt_does_not_end_the_next_one() {
    let world = World::agreed(100, 0).await;
    let id = released(&world, 800_000).await;
    let failed = Payment::Failed {
        movement_id: None,
        reason: "refused_by_bank".to_owned(),
    };
    let stall = Arc::new(tokio::sync::Semaphore::new(0));
    world.parts.state().stall = Some(Arc::clone(&stall));
    let (module, mut context) = (world.module.clone(), world.context());
    let mut context = world.context();
    let slow = world.module.resume(&mut context);
    let others = async {
        while world.parts.state().stall.is_some() {
            tokio::task::yield_now().await;
        }
        // A second worker finds nothing under the key, submits it and learns that it failed.
        world.parts.state().script.push_back(Payment::NotSent);
        world.parts.state().script.push_back(failed.clone());
        resume(&world).await;
        assert_eq!(state(&world, &id), "failed");
        assert!(set_account(&world, "xac_01m8qedc00e008000000000001", 2).await);
        world.parts.state().lose_answer = true;
        resume(&world).await;
        assert_eq!(state(&world, &id), "paying");
        // Now the first worker gets its answer.
        world.parts.state().script.push_back(failed.clone());
        stall.add_permits(1);
    };
    let (slow, ()) = tokio::join!(slow, others);
    slow.unwrap();
    assert_eq!(state(&world, &id), "paying");
    let row = "SELECT outcome FROM settlement.payout WHERE attempt = 2";
    assert_eq!(world.ask(row), "pending");
}

// Verifies: STL-012.
#[tokio::test]
async fn a_hostile_ledger_pays_nothing() {
    let world = World::agreed(100, 0).await;
    let huge = |seq| Line {
        fee: 0,
        ..line(seq, i64::MAX, 0, 0)
    };
    let cases: [(Vec<Line>, Option<&str>, Option<&str>); 5] = [
        (vec![line(1, 100_000, 0, 0)], Some("lac_other"), None),
        (vec![line(1, 100_000, 0, 0)], None, Some("USD")),
        (
            vec![line(2, 100_000, 0, 0), line(1, 100_000, 0, 0)],
            None,
            None,
        ),
        (
            vec![line(1, 100_000, 0, 0), line(1, 100_000, 0, 0)],
            None,
            None,
        ),
        (vec![huge(1), huge(2)], None, None),
    ];
    for (lines, account, currency) in cases {
        {
            let mut parts = world.parts.state();
            parts.lines = lines;
            parts.wrong_account = account.map(str::to_owned);
            parts.wrong_currency = currency.map(str::to_owned);
        }
        let mut context = world.context();
        let cut = world.module.cut_off(&mut context, MERCHANT, "ETB").await;
        assert!(cut.is_err(), "{cut:?}");
    }
    assert_eq!(world.ask("SELECT count(*) FROM settlement.batch_line"), "0");
    let closed = "SELECT count(*) FROM settlement.batch WHERE state <> 'open'";
    assert_eq!(world.ask(closed), "0");
    // A negative fee gives what was never taken: the batch is held.
    world.parts.state().wrong_account = None;
    world.parts.state().wrong_currency = None;
    world.parts.state().lines = vec![line(1, 100_000, -50_000, 0)];
    let id = world.cut().await.unwrap();
    assert_eq!(state(&world, &id), "held");
    assert!(!approve(&world, &id, 1, Release).await);
    assert_eq!(world.parts.state().submitted.len(), 0);
}

// Verifies: STL-025, STL-003.
#[tokio::test]
async fn an_agreement_does_not_bring_a_returned_account_back() {
    let world = World::new().await;
    let mut agreed = agreement(100, 0);
    (agreed.to_wallet, agreed.destination_id) = (false, Some("dst-1".to_owned()));
    let mut context = world.context();
    let stored = world.module.put_agreement(&mut context, &agreed).await;
    assert_eq!(stored.unwrap(), Ok(1));
    owner(
        &world,
        "payout_account",
        "UPDATE settlement.payout_account SET returned = true",
    );
    agreed.valid_from = kit_ids::Instant::from_unix_millis(1_100_000_000_000).unwrap();
    let stored = world.module.put_agreement(&mut context, &agreed).await;
    assert_eq!(stored.unwrap(), Ok(2));
    let row = "SELECT returned FROM settlement.payout_account";
    assert_eq!(world.ask(row), "t");
}

// Verifies: STL-026.
#[tokio::test]
async fn a_new_account_does_not_release_a_failed_payout_of_a_suspended_merchant() {
    let world = World::agreed(100, 0).await;
    let id = released(&world, 800_000).await;
    let failed = Payment::Failed {
        movement_id: None,
        reason: "refused_by_bank".to_owned(),
    };
    world.parts.state().script.push_back(failed);
    resume(&world).await;
    assert_eq!(state(&world, &id), "failed");
    let mut context = world.context();
    let told = world.module.status_changed(&mut context, MERCHANT, true);
    told.await.unwrap();
    assert!(set_account(&world, "xac_01m8qedc00e008000000000001", 2).await);
    resume(&world).await;
    assert_eq!(state(&world, &id), "held");
    assert_eq!(world.parts.state().submitted.len(), 1);
}
