// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lifting a stop with the signatures of staff, and the list of releases, on a real database.

use proofs::{
    Cover, Effect, Keys, Language, LiftProof, Restrict, Restriction, Scope, ServiceLevel,
    StaffKind, Stop, StopAction, StopId, UnprovenLift, Word as _,
};

use super::bench::{Peer, RELEASE, id, noon, party, text};
use super::staff::{CONSOLE, PORTAL, signed};
use super::staff_register::content;
use super::stored::World;
use crate::refusal::GuardError::{EvidenceInvalid, Stopped};
use crate::request::StaffSignature;
use crate::service::{ReleaseChange, lift_content};
use crate::time::{DAY, HOUR, after};

fn stopper() -> Peer {
    Peer::second_key("watch", 10)
}

impl World {
    /// A world in which the watch signs orders, with persons 3 and 4 who may lift and approve.
    async fn guarded() -> Self {
        let mut world = World::new(50_000_000).await;
        let keys = [world.cell.watch.key::<Cover>(), stopper().key::<Stop>()];
        world.cell.home.watch.keys = Keys::new(keys.into()).unwrap();
        // Persons and rights are entered the day before, so that their waiting time is over.
        let noon_again = world.now();
        world.rewind(DAY + 2 * HOUR);
        world.founded().await;
        let rights = ["wallet.watch.lift", "wallet.config.approve"];
        for n in [3, 4] {
            world.person(n).await;
            world.assign(n, &rights, None).await;
        }
        world.advance(noon_again.as_millis() - world.now().as_millis());
        world
    }

    /// An order of the watch and its ID.
    fn order(n: u64, action: StopAction) -> (String, StopId) {
        let watch = stopper();
        let named: StopId = id("stp", n);
        let body = Stop {
            n,
            action,
            reason: text("finding"),
            until: None,
        };
        let later = after(noon(), 30 * DAY);
        let common = watch.common(&named.write(), noon(), later);
        (watch.sign(&common, &body), named)
    }

    async fn stop(&self, n: u64, scope: Scope, level: Option<ServiceLevel>) {
        let action = StopAction::Restrict(Restrict {
            restriction: Restriction::Stop,
            scope,
            level,
        });
        let (statement, _) = Self::order(n, action);
        let guard = self.guard();
        guard.put_stop(&self.watch(), &statement).await.unwrap();
    }

    fn lift(
        &self,
        n: u64,
        scope: Scope,
        level: Option<ServiceLevel>,
        signers: &[(u8, &str)],
    ) -> (String, Vec<StaffSignature>) {
        let complete = lift_content(n, &scope, level).unwrap();
        let (statement, named) = Self::order(
            n,
            StopAction::Lift(UnprovenLift {
                scope,
                level,
                needs: LiftProof::TwoStaff,
            }),
        );
        let named = named.write();
        let what = (StaffKind::StopLift, named.as_str());
        let content = content(
            self.now(),
            what,
            "watch.SignLift",
            &complete,
            Effect::Loosens,
        );
        let signatures = signers
            .iter()
            .map(|(signer, origin)| signed(*signer, &content, origin))
            .collect();
        (statement, signatures)
    }

    fn release(&self, digest: &str, ended: bool, signers: &[(u8, &str)]) -> ReleaseChange {
        let mut change = ReleaseChange {
            digest: text(digest),
            languages: vec![Language::read("en").unwrap()],
            ended,
            signatures: Vec::new(),
        };
        let complete = change.complete().unwrap();
        let effect = if ended {
            Effect::Tightens
        } else {
            Effect::Loosens
        };
        let what = (StaffKind::Config, digest);
        let content = content(self.now(), what, "guard.ApplyReleases", &complete, effect);
        change.signatures = signers
            .iter()
            .map(|(signer, origin)| signed(*signer, &content, origin))
            .collect();
        change
    }
}

/// A new request of the person, with a number that no request before had.
async fn ask(world: &World, n: u64) -> Result<(), crate::refusal::GuardError> {
    world.ask(&world.request(n, n)).await.map(|_| ())
}

const TWO: [(u8, &str); 2] = [(3, PORTAL), (4, CONSOLE)];

// Verifies: GRD-018.
#[tokio::test]
async fn a_stop_is_lifted_only_by_two_persons_with_the_right() {
    let world = World::guarded().await;
    let scope = || Scope::Party(party(1));
    world.stop(1, scope(), None).await;
    let (guard, watch) = (world.guard(), world.watch());
    let wrong: [&[(u8, &str)]; 4] = [
        &[(3, CONSOLE)],
        &[(3, PORTAL), (3, CONSOLE)],
        &[(3, PORTAL), (4, PORTAL)],
        &[(1, PORTAL), (4, CONSOLE)],
    ];
    for signers in wrong {
        let (statement, signatures) = world.lift(2, scope(), None, signers);
        let answer = guard.lift_stop(&watch, &statement, &signatures).await;
        assert_eq!(answer, Err(EvidenceInvalid));
    }
    let (statement, signatures) = world.lift(2, scope(), None, &TWO);
    assert_eq!(
        guard.put_stop(&watch, &statement).await,
        Err(EvidenceInvalid)
    );
    // Signatures for one scope lift no other.
    let (other, _) = world.lift(2, Scope::Cell, Some(ServiceLevel::Normal), &TWO);
    let answer = guard.lift_stop(&watch, &other, &signatures).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    let engine = world.engine();
    let answer = guard.lift_stop(&engine, &statement, &signatures).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    assert_eq!(ask(&world, 1).await, Err(Stopped));
    guard
        .lift_stop(&watch, &statement, &signatures)
        .await
        .unwrap();
    assert_eq!(ask(&world, 2).await, Ok(()));
    world.stop(3, scope(), None).await;
    // The lift that was used ends nothing that came after it.
    guard
        .lift_stop(&watch, &statement, &signatures)
        .await
        .unwrap();
    assert_eq!(ask(&world, 3).await, Err(Stopped));
}

// Verifies: GRD-018.
#[tokio::test]
async fn no_order_widens_the_level_of_the_cell_by_itself() {
    let world = World::guarded().await;
    let closed = Some(ServiceLevel::ReadOnly);
    world.stop(1, Scope::Cell, closed).await;
    let action = StopAction::Restrict(Restrict {
        restriction: Restriction::Tighten,
        scope: Scope::Cell,
        level: Some(ServiceLevel::Normal),
    });
    let (statement, _) = World::order(2, action);
    let (guard, watch) = (world.guard(), world.watch());
    guard.put_stop(&watch, &statement).await.unwrap();
    assert_eq!(ask(&world, 1).await, Err(Stopped));
    let normal = Some(ServiceLevel::Normal);
    let (statement, signatures) = world.lift(3, Scope::Cell, normal, &TWO);
    guard
        .lift_stop(&watch, &statement, &signatures)
        .await
        .unwrap();
    assert_eq!(ask(&world, 2).await, Ok(()));
}

// Verifies: GRD-019.
#[tokio::test]
async fn a_release_counts_with_two_signatures_and_ends_with_one() {
    let world = World::guarded().await;
    let (guard, staff) = (world.guard(), world.staff_part());
    let releases = "SELECT count(*) FROM guard.release WHERE NOT ended";
    for signers in [&[(3, PORTAL)][..], &[(3, PORTAL), (3, CONSOLE)][..]] {
        let change = world.release("release-two", false, signers);
        let answer = guard.apply_releases(&staff, &[change]).await;
        assert_eq!(answer, Err(EvidenceInvalid));
    }
    let approval = world.release("release-two", false, &TWO);
    let answer = guard
        .apply_releases(&world.engine(), std::slice::from_ref(&approval))
        .await;
    assert_eq!(answer, Err(EvidenceInvalid));
    for _ in 0..2 {
        let approval = std::slice::from_ref(&approval);
        guard.apply_releases(&staff, approval).await.unwrap();
    }
    assert_eq!(world.db.count(releases).await, 2);
    let end = world.release(RELEASE, true, &[(3, PORTAL)]);
    guard.apply_releases(&staff, &[end]).await.unwrap();
    assert_eq!(ask(&world, 1).await, Err(EvidenceInvalid));
    let again = world.release(RELEASE, false, &TWO);
    let answer = guard.apply_releases(&staff, &[again]).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    let module = world.db.as_module().await;
    for sql in [
        "UPDATE guard.release SET ended = false WHERE ended",
        "UPDATE guard.release SET languages = '{de}'",
        "DELETE FROM guard.release",
    ] {
        assert!(module.batch_execute(sql).await.is_err(), "{sql}");
    }
}

// Verifies: GRD-019.
#[tokio::test]
async fn a_stop_order_ends_a_release_at_once() {
    let world = World::guarded().await;
    world.stop(1, Scope::Release(text(RELEASE)), None).await;
    assert_eq!(ask(&world, 1).await, Err(EvidenceInvalid));
}
