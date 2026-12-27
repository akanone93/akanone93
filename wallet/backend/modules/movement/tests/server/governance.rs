// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use movement::MovementApprovalLevel::{Approve, ApprovePlus};
use movement::{ApprovalRule, Barred, MovementEndpointKind, MovementState};

use crate::world::{World, key};

/// A rule that applies always.
fn always(level: &str) -> ApprovalRule {
    ApprovalRule {
        from: None,
        known_payee: None,
        channel: None,
        risk_hint: None,
        level: level.to_owned(),
    }
}

// Verifies: MOV-050.
// Example: MOV-050/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_rule_only_raises_the_level() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let mut other = world.quote(&alice, bob.wallet, 1_000).await.unwrap().amount;
    let from = |units| Some(kit_money::Money::new(other.currency(), units));
    let raise = || always("approve+");
    let mut cases = vec![
        (vec![], Approve),
        (vec![always("session")], Approve),
        (vec![always("approve")], Approve),
        (vec![raise()], ApprovePlus),
        // A word that is not known, also none, and the strictest of several rules.
        (vec![always("something")], ApprovePlus),
        (vec![always("")], ApprovePlus),
        (vec![always("session"), raise()], ApprovePlus),
    ];
    let mut one = |change: &dyn Fn(&mut ApprovalRule), expected| {
        let mut rule = raise();
        change(&mut rule);
        cases.push((vec![rule], expected));
    };
    one(&|r| r.from = from(1_000), ApprovePlus);
    one(&|r| r.from = from(1_001), Approve);
    one(&|r| r.known_payee = Some(false), ApprovePlus);
    one(&|r| r.known_payee = Some(true), Approve);
    one(&|r| r.channel = Some("app".to_owned()), ApprovePlus);
    one(&|r| r.channel = Some("ussd".to_owned()), Approve);
    one(
        &|r| r.risk_hint = Some("new_device".to_owned()),
        ApprovePlus,
    );
    one(&|r| r.risk_hint = Some("other".to_owned()), Approve);
    let foreign = kit_money::Currency::parse("USD").unwrap();
    other = kit_money::Money::new(foreign, 9_999_999);
    one(&|r| r.from = Some(other), ApprovePlus);
    *world.outside.hint.lock().unwrap() = Some("new_device".to_owned());
    for (rules, expected) in cases {
        world.outside.approval.lock().unwrap().clone_from(&rules);
        let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
        assert_eq!(quote.approval_level, expected, "{rules:?}");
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
    *world.outside.approval.lock().unwrap() = vec![always("")];
    let raised = world.submit(&alice, &quoted, key(world.next()), true).await;
    assert_eq!(raised.unwrap().state, MovementState::Refused);
    world.outside.approval.lock().unwrap().clear();
    let mut bars = [Barred::default(), Barred::default(), Barred::default()];
    bars[0].roles.push("customer".to_owned());
    bars[1].channels.push("app".to_owned());
    bars[2].endpoints.push(MovementEndpointKind::Wallet);
    for barred in bars {
        let quoted = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
        *world.outside.barred.lock().unwrap() = barred;
        assert!(world.quote(&alice, bob.wallet, 1_000).await.is_err());
        let submitted = world.submit(&alice, &quoted, key(world.next()), true).await;
        assert_eq!(submitted.unwrap().state, MovementState::Refused);
        *world.outside.barred.lock().unwrap() = Barred::default();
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
