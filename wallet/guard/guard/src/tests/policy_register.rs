// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The policy on a real database: two signatures, the wait of a loosening, tightening at once,
//! the bounds, objections and two versions at the same moment.

use std::sync::atomic::Ordering;

use proofs::{Effect, StaffKind};

use super::bench::{policy_content, text};
use super::staff::{CONSOLE, PORTAL, signed};
use super::staff_register::content;
use super::stored::World;
use crate::policy::{CapKind, CapValue, PolicyContent};
use crate::refusal::GuardError::{EvidenceInvalid, PolicyRefused};
use crate::request::StaffSignature;
use crate::service::policy_reference;
use crate::time::{DAY, HOUR, MINUTE};

/// The policy of the register, with the daily cap of a payer changed.
fn party_day(minor: u64) -> String {
    let mut content = world_policy();
    for cap in &mut content.caps {
        if cap.kind == CapKind::PartyDay {
            cap.value = CapValue::Amount(super::bench::money(minor));
        }
    }
    content.complete().unwrap()
}

fn world_policy() -> PolicyContent {
    let mut content = policy_content();
    content.cover_allowance.clear();
    content.cover_wait = 1000;
    content
}

impl World {
    /// Persons 3 and 4 administer the guard and may sign policies; person 5 has the right and is
    /// no administrator.
    async fn administrators(&mut self) {
        self.founded().await;
        for n in [3, 4, 5] {
            self.person(n).await;
        }
        for n in [3, 4] {
            self.assign(n, &["wallet.guard.policy"], Some("guard"))
                .await;
        }
        self.assign(5, &["wallet.guard.policy"], None).await;
        self.advance(DAY + HOUR);
    }

    fn signature(
        &self,
        n: u8,
        (version, op, effect): (u32, &str, Effect),
        policy: &str,
        origin: &str,
    ) -> StaffSignature {
        let reference = policy_reference(version);
        let what = (StaffKind::Policy, reference.as_str());
        signed(n, &content(self.now(), what, op, policy, effect), origin)
    }

    async fn policy(
        &self,
        version: u32,
        policy: &str,
        effect: Effect,
    ) -> Result<u32, crate::refusal::GuardError> {
        let what = (version, "guard.SignPolicy", effect);
        let first = self.signature(3, what, policy, CONSOLE);
        let second = self.signature(4, what, policy, CONSOLE);
        let (guard, staff) = (self.guard(), self.staff_part());
        guard.propose_policy(&staff, policy, &first).await?;
        guard.sign_policy(&staff, &second).await
    }

    /// The version that acts at this moment.
    async fn acting(&self) -> i64 {
        let query = "SELECT coalesce(max(version), 0)::bigint FROM guard.policy p \
                     WHERE (NOT loosens OR effective_at <= $1) AND NOT EXISTS (\
                     SELECT FROM guard.policy_objection o WHERE o.version = p.version)";
        let now = i64::try_from(self.now().as_millis()).unwrap();
        let row = self.db.owner.query_one(query, &[&now]).await.unwrap();
        row.get(0)
    }
}

// Verifies: GRD-030.
#[tokio::test]
async fn a_policy_needs_two_administrators_in_the_safety_console() {
    let mut world = World::new(1_000_000).await;
    world.administrators().await;
    let lower = party_day(11_000_000);
    let what = (2, "guard.SignPolicy", Effect::Tightens);
    let (guard, staff) = (world.guard(), world.staff_part());
    let first = world.signature(3, what, &lower, CONSOLE);
    for (n, origin) in [(5, CONSOLE), (1, CONSOLE), (3, PORTAL)] {
        let wrong = world.signature(n, what, &lower, origin);
        let answer = guard.propose_policy(&staff, &lower, &wrong).await;
        assert_eq!(answer, Err(PolicyRefused));
    }
    let answer = guard.propose_policy(&world.engine(), &lower, &first).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    guard.propose_policy(&staff, &lower, &first).await.unwrap();
    for (n, origin) in [(3, CONSOLE), (5, CONSOLE), (4, PORTAL)] {
        let wrong = world.signature(n, what, &lower, origin);
        let answer = guard.sign_policy(&staff, &wrong).await;
        assert_eq!(answer, Err(PolicyRefused));
    }
    assert_eq!(world.acting().await, 1);
    let second = world.signature(4, what, &lower, CONSOLE);
    assert_eq!(guard.sign_policy(&staff, &second).await, Ok(2));
    assert_eq!(guard.sign_policy(&staff, &second).await, Ok(2));
    assert_eq!(world.acting().await, 2);
}

// Verifies: GRD-031, GRD-032.
#[tokio::test]
async fn a_loosening_waits_and_a_tightening_acts_at_once() {
    let mut world = World::new(1_000_000).await;
    world.administrators().await;
    let higher = party_day(13_000_000);
    // What was signed as a tightening is no loosening.
    let answer = world.policy(2, &higher, Effect::Tightens).await;
    assert_eq!(answer, Err(PolicyRefused));
    assert_eq!(world.policy(2, &higher, Effect::Loosens).await, Ok(2));
    assert_eq!(world.acting().await, 1);
    world.advance(DAY - MINUTE);
    assert_eq!(world.acting().await, 1);
    world.advance(MINUTE);
    assert_eq!(world.acting().await, 2);
    let lower = party_day(9_000_000);
    assert_eq!(world.policy(3, &lower, Effect::Tightens).await, Ok(3));
    assert_eq!(world.acting().await, 3);
    // Also when the clock is behind afterwards.
    world.at.0.fetch_sub(HOUR, Ordering::SeqCst);
    assert_eq!(world.acting().await, 3);
}

// Verifies: GRD-031.
#[tokio::test]
async fn a_tightening_replaces_a_loosening_that_still_waits() {
    let mut world = World::new(1_000_000).await;
    world.administrators().await;
    let (higher, lower) = (party_day(13_000_000), party_day(9_000_000));
    world.policy(2, &higher, Effect::Loosens).await.unwrap();
    world.policy(3, &lower, Effect::Tightens).await.unwrap();
    world.advance(2 * DAY);
    assert_eq!(world.acting().await, 3);
    // The older one is not taken again under its number.
    let again = world.policy(2, &higher, Effect::Loosens).await;
    assert_eq!(again, Err(PolicyRefused));
}

// Verifies: GRD-031.
#[tokio::test]
async fn one_objection_stops_a_loosening_for_good() {
    let mut world = World::new(1_000_000).await;
    world.administrators().await;
    let higher = party_day(13_000_000);
    world.policy(2, &higher, Effect::Loosens).await.unwrap();
    world.advance(5 * HOUR);
    let (guard, staff) = (world.guard(), world.staff_part());
    let what = (2, "guard.ObjectPolicy", Effect::Tightens);
    let reason = text("not agreed");
    let wrong = world.signature(5, what, &higher, CONSOLE);
    let answer = guard.object_policy(&staff, 2, &reason, &wrong).await;
    assert_eq!(answer, Err(PolicyRefused));
    let objection = world.signature(4, what, &higher, CONSOLE);
    guard
        .object_policy(&staff, 2, &reason, &objection)
        .await
        .unwrap();
    world.advance(2 * DAY);
    assert_eq!(world.acting().await, 1);
    // A policy that acts cannot be objected away.
    let what = (1, "guard.ObjectPolicy", Effect::Tightens);
    let first = world_policy().complete().unwrap();
    let late = world.signature(4, what, &first, CONSOLE);
    let answer = guard.object_policy(&staff, 1, &reason, &late).await;
    assert_eq!(answer, Err(PolicyRefused));
}

// Verifies: GRD-033.
#[tokio::test]
async fn a_policy_outside_the_bounds_is_refused_whoever_signs() {
    let mut world = World::new(1_000_000).await;
    world.administrators().await;
    let mut short = world_policy();
    short.loosen_wait = HOUR;
    let too_high = party_day(60_000_001);
    for content in [short.complete().unwrap(), too_high] {
        let answer = world.policy(2, &content, Effect::Loosens).await;
        assert_eq!(answer, Err(PolicyRefused));
    }
}

// Verifies: GRD-030.
#[tokio::test]
async fn of_two_policies_at_the_same_moment_one_is_entered() {
    let mut world = World::new(1_000_000).await;
    world.administrators().await;
    let mut seconds = Vec::new();
    for minor in [11_000_000, 10_000_000] {
        let content = party_day(minor);
        let what = (2, "guard.SignPolicy", Effect::Tightens);
        let first = world.signature(3, what, &content, CONSOLE);
        let (guard, staff) = (world.guard(), world.staff_part());
        guard
            .propose_policy(&staff, &content, &first)
            .await
            .unwrap();
        seconds.push(world.signature(4, what, &content, CONSOLE));
    }
    let (one, other, staff) = (world.guard(), world.guard(), world.staff_part());
    let (one, other) = tokio::join!(
        one.sign_policy(&staff, &seconds[0]),
        other.sign_policy(&staff, &seconds[1]),
    );
    assert_eq!(u8::from(one.is_ok()) + u8::from(other.is_ok()), 1);
    let count = "SELECT count(*) FROM guard.policy";
    assert_eq!(world.db.count(count).await, 2);
}

// Verifies: GRD-031.
#[tokio::test]
async fn the_database_holds_the_order_and_the_wait_of_policies() {
    let mut world = World::new(1_000_000).await;
    world.administrators().await;
    world.ask(&world.request(1, 1)).await.ok();
    let module = world.db.as_module().await;
    let insert = "INSERT INTO guard.policy (version, content, digest, effective_at, loosens) \
                  VALUES";
    let digest = "decode(repeat('00', 32), 'hex')";
    for sql in [
        format!("{insert} (1, 'x', {digest}, 0, false)"),
        format!("{insert} (7, 'x', {digest}, 0, false)"),
        format!("{insert} (2, 'x', {digest}, 0, true)"),
        "UPDATE guard.policy SET effective_at = 0".into(),
        "DELETE FROM guard.policy".into(),
        "DELETE FROM guard.policy_objection".into(),
        "INSERT INTO guard.policy_objection VALUES (1, 'x', 'late', 0)".into(),
    ] {
        assert!(module.batch_execute(&sql).await.is_err(), "{sql}");
    }
}
