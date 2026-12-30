// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `failed` to `carried` (settlement.md 3.1): only after the last attempt has certainly
//! failed, and only where the account cannot be used.

use settlement::SettlementBatchDecision::Release;
use settlement::*;

use crate::database::owner;
use crate::faults::{released, resume, set_account};
use crate::rows::to_account;
use crate::world::{MERCHANT, World, entry, fresh_movement, line};
use crate::{approve, state};

const ACCOUNT_AT_BANK: &str = "xac_01m8qedc00e008000000000001";

/// A released payout of 500,000 to the wallet that has certainly failed.
async fn failed_to_wallet() -> (World, String) {
    let world = World::agreed(100, 0).await;
    let id = released(&world, 500_000).await;
    world.parts.state().fail_next = true;
    resume(&world).await;
    assert_eq!(state(&world, &id), "failed");
    (world, id)
}

// Verifies: STL-024, STL-010, STL-022.
#[tokio::test]
async fn a_failed_wallet_payout_goes_into_the_next_batch_and_is_paid_once() {
    let (world, id) = failed_to_wallet().await;
    resume(&world).await;
    assert_eq!(state(&world, &id), "carried");
    // The hold over the payout ends; the money stays with the merchant.
    assert_eq!(world.parts.state().holds, [500_000, -500_000]);
    resume(&world).await;
    assert_eq!(world.parts.state().holds, [500_000, -500_000]);
    world.parts.state().lines.push(line(2, 1_000, 0, 0));
    let next = world.cut().await.unwrap();
    if state(&world, &next) == "held" {
        assert!(approve(&world, &next, 2, Release).await);
    }
    resume(&world).await;
    assert_eq!(state(&world, &next), "paid");
    let paid = "SELECT count(*), sum(amount) FROM settlement.payout WHERE outcome = 'completed'";
    assert_eq!(world.ask(paid), "1|501000");
}

// Verifies: STL-022, STL-023.
#[tokio::test]
async fn nothing_is_carried_while_the_outcome_is_not_certain() {
    let (world, id) = failed_to_wallet().await;
    let moved = || Payment::Completed {
        movement_id: fresh_movement(),
        amount: 500_000,
    };
    let pending = Payment::Pending {
        movement_id: fresh_movement(),
    };
    for said in [Payment::Unknown, pending, moved()] {
        world.parts.state().script.push_back(said.clone());
        resume(&world).await;
        assert_eq!(state(&world, &id), "failed", "{said:?}");
    }
    assert_eq!(world.parts.state().holds, [500_000]);
}

// Verifies: STL-026.
#[tokio::test]
async fn a_suspended_merchant_keeps_the_hold() {
    let (world, id) = failed_to_wallet().await;
    let mut context = world.context();
    let told = world.module.status_changed(&mut context, MERCHANT, true);
    told.await.unwrap();
    resume(&world).await;
    assert_eq!(state(&world, &id), "failed");
    assert_eq!(world.parts.state().holds, [500_000]);
}

// Verifies: STL-024.
#[tokio::test]
async fn a_failed_account_payout_is_carried_only_when_the_account_cannot_be_used() {
    let world = to_account().await;
    assert!(set_account(&world, ACCOUNT_AT_BANK, 2).await);
    let id = released(&world, 500_000).await;
    world.parts.state().fail_next = true;
    resume(&world).await;
    // The account can be used: the batch waits for its owner.
    resume(&world).await;
    assert_eq!(state(&world, &id), "failed");
    let mut ended = entry(ACCOUNT_AT_BANK, MERCHANT, crate::world::PARTY);
    ended.ended = true;
    let accounts = [(ACCOUNT_AT_BANK.to_owned(), ended)];
    world.parts.state().accounts = accounts.into();
    // No answer of the register is no proof.
    world.parts.state().destination_down = true;
    resume(&world).await;
    assert_eq!(state(&world, &id), "failed");
    let mut agreed = crate::world::agreement(100, 0);
    (agreed.to_wallet, agreed.destination_id) = (false, Some(ACCOUNT_AT_BANK.to_owned()));
    let stored = world
        .module
        .put_agreement(&mut world.context(), &agreed)
        .await;
    assert_eq!(stored, Err(settlement::SettlementError::AgreementInvalid));
    world.parts.state().destination_down = false;
    resume(&world).await;
    assert_eq!(state(&world, &id), "carried");
    assert_eq!(world.parts.state().holds, [500_000, -500_000]);
}

// Verifies: STL-022, STL-023.
#[tokio::test]
async fn the_database_carries_only_a_batch_whose_payout_has_certainly_failed() {
    let carry =
        |id: &str| format!("UPDATE settlement.batch SET state = 'carried' WHERE id = '{id}'");
    let refused = |world: &World, id: &str, why: &str| {
        let found = world.refused(&carry(id));
        assert!(found.contains(why), "{found}");
    };
    let paying = World::agreed(100, 0).await;
    let id = released(&paying, 500_000).await;
    paying.parts.state().lose_answer = true;
    resume(&paying).await;
    assert_eq!(state(&paying, &id), "paying");
    refused(&paying, &id, "does not go this way");

    let (world, id) = failed_to_wallet().await;
    let outcome = |to: &str| format!("UPDATE settlement.payout SET outcome = '{to}'");
    owner(&world, "payout", &outcome("pending"));
    refused(&world, &id, "has not failed");
    owner(&world, "payout", &outcome("failed"));
    // Another attempt that is live, beside the last one that has failed.
    let other = "INSERT INTO settlement.payout (cause_id, batch_id, attempt, amount, currency, \
         pay_to, destination_id, outcome) SELECT cause_id, batch_id, 2, amount, currency, \
         pay_to, destination_id, 'pending' FROM settlement.payout";
    owner(&world, "payout", other);
    refused(&world, &id, "has not failed");
    assert_eq!(state(&world, &id), "failed");
}
