// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use movement::MovementApprovalLevel::{Approve, ApprovePlus};
use movement::{MovementState, RuleAnswer};

use crate::world::{World, key};

// Verifies: MOV-050.
// Example: MOV-050/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_rule_only_raises_the_level() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let level = |text: &str| RuleAnswer::Level(text.to_owned());
    let cases = [
        (RuleAnswer::Nothing, Approve),
        (level("session"), Approve),
        (level("approve+"), ApprovePlus),
        (level("something"), ApprovePlus),
        (RuleAnswer::Unreadable, ApprovePlus),
    ];
    for (rule, expected) in cases {
        *world.outside.approval.lock().unwrap() = rule.clone();
        let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
        assert_eq!(quote.approval_level, expected, "{rule:?}");
    }
    let role = world.db.psql(
        "movement",
        &["UPDATE movement.quote SET approval_level = 'session'"],
    );
    assert!(role.is_err());
}

// Verifies: MOV-050, MOV-073.
// Example: MOV-073/a.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_raised_or_restricted_after_the_quote_is_not_booked() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let quoted = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    *world.outside.approval.lock().unwrap() = RuleAnswer::Unreadable;
    let raised = world.submit(&alice, &quoted, key(world.next()), true).await;
    assert_eq!(raised.unwrap().state, MovementState::Refused);
    *world.outside.approval.lock().unwrap() = RuleAnswer::Nothing;
    for barred in ["customer", "app", "Wallet"] {
        let quoted = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
        *world.outside.barred.lock().unwrap() = Some(barred);
        assert!(world.quote(&alice, bob.wallet, 1_000).await.is_err());
        let submitted = world.submit(&alice, &quoted, key(world.next()), true).await;
        assert_eq!(submitted.unwrap().state, MovementState::Refused);
        *world.outside.barred.lock().unwrap() = None;
    }
    let quoted = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    world.outside.rules.lock().unwrap().remove("p2p_transfer");
    assert!(world.quote(&alice, bob.wallet, 1_000).await.is_err());
    let off = world.submit(&alice, &quoted, key(world.next()), true).await;
    assert_eq!(off.unwrap().state, MovementState::Refused);
}

// Verifies: MOV-071.
// Example: MOV-071/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_version_of_a_movement_is_not_rewritten() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let paid = world.pay(&alice, bob.wallet, 1_000).await;
    assert_eq!(paid.definition_version, 1);
    let role = world.db.psql(
        "movement",
        &["UPDATE movement.movement SET definition_version = 2"],
    );
    assert!(role.is_err());
}
