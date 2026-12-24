// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The staff key list on a real database: the ceremony, entries, what has ended and the wait for
//! the administrators of the guard.

use std::sync::atomic::Ordering;

use proofs::{
    Date, Effect, Hash, Instant, Keys, StaffContent, StaffKey, StaffKeys, StaffKind, StaffListId,
    Word as _,
};

use super::bench::{Pair, Peer, id, noon, text};
use super::staff::{CONSOLE, PORTAL, signed};
use super::stored::World;
use crate::refusal::GuardError::EvidenceInvalid;
use crate::staff::entries::{EntryKind, StaffEntry};
use crate::time::{DAY, HOUR, MINUTE, after};

pub(super) fn day(year: u16) -> Date {
    Date::new(year, 1, 1).unwrap()
}

fn staff_id(n: u8) -> proofs::StaffId {
    id("stf", u64::from(n))
}

/// The list of the ceremony with these persons, signed once by each custodian.
fn ceremony(world: &mut World, persons: &[u8]) -> (String, String) {
    let first = Peer::new("custodians", 20);
    let second = Peer::second_key("custodians", 21);
    let keys = [first.key::<StaffKeys>(), second.key::<StaffKeys>()];
    world.cell.home.custodians.identity = first.identity.clone();
    world.cell.home.custodians.keys = Keys::new(keys.into()).unwrap();
    let keys = persons.iter().map(|n| {
        let public = Pair::new(210 + n).public;
        StaffKey::new(staff_id(*n), &[*n; 16], &public, (day(2026), day(2027))).unwrap()
    });
    let body = StaffKeys {
        n: 1,
        before: None,
        keys: keys.collect(),
    };
    let named: StaffListId = id("skl", 1);
    let now = world.now();
    let common = first.common(&named.write(), now, after(now, HOUR));
    (first.sign(&common, &body), second.sign(&common, &body))
}

/// The content that signers of an entry see.
pub(super) fn content(
    now: Instant,
    (kind, reference): (StaffKind, &str),
    op: &str,
    complete: &str,
    effect: Effect,
) -> StaffContent {
    StaffContent {
        kind,
        op: text(op),
        reference: text(reference),
        digest: Hash::of(complete.as_bytes()),
        effect,
        amount: None,
        currency: None,
        to: None,
        not_before: now,
        expires: after(now, 10 * MINUTE),
    }
}

/// An entry about person `n`, signed by these persons at these origins.
pub(super) fn entry(
    now: Instant,
    kind: EntryKind,
    n: u8,
    (rights, group): (&[&str], Option<&str>),
    signers: &[(u8, &str)],
) -> StaffEntry {
    let new_key = matches!(kind, EntryKind::FirstKey | EntryKind::FurtherKey);
    let days = new_key || kind == EntryKind::Assignment;
    let mut entry = StaffEntry {
        kind,
        staff: staff_id(n),
        credential: new_key.then(|| vec![n; 16]),
        public_key: new_key.then(|| Pair::new(210 + n).public),
        rights: rights.iter().map(|right| (*right).to_owned()).collect(),
        group: group.map(Into::into),
        first_day: days.then(|| day(2026)),
        last_day: days.then(|| day(2027)),
        signatures: Vec::new(),
    };
    let reference = entry.staff.write();
    let complete = entry.complete().unwrap();
    let what = (StaffKind::Access, reference.as_str());
    let content = content(
        now,
        what,
        "guard.ApplyStaffKeys",
        &complete,
        Effect::Loosens,
    );
    entry.signatures = signers
        .iter()
        .map(|(signer, origin)| signed(*signer, &content, origin))
        .collect();
    entry
}

impl World {
    pub(super) fn staff_part(&self) -> String {
        self.cell.home.staff_part.clone()
    }

    pub(super) fn now(&self) -> Instant {
        Instant::from_millis(self.at.0.load(Ordering::SeqCst)).unwrap()
    }

    pub(super) fn advance(&self, millis: u64) {
        self.at.0.fetch_add(millis, Ordering::SeqCst);
    }

    pub(super) fn rewind(&self, millis: u64) {
        self.at.0.fetch_sub(millis, Ordering::SeqCst);
    }

    /// Persons 1 and 2 from the ceremony.
    pub(super) async fn founded(&mut self) {
        let (first, second) = ceremony(self, &[1, 2]);
        self.guard()
            .apply_ceremony(&self.staff_part(), &first, &second)
            .await
            .unwrap();
    }

    pub(super) async fn apply(
        &self,
        entries: &[StaffEntry],
    ) -> Result<(), crate::refusal::GuardError> {
        self.guard()
            .apply_staff_keys(&self.staff_part(), entries)
            .await
    }

    /// A first key for person `n`, entered by persons 1 and 2.
    pub(super) async fn person(&self, n: u8) {
        let signers = [(1, PORTAL), (2, CONSOLE)];
        let key = entry(self.now(), EntryKind::FirstKey, n, (&[], None), &signers);
        self.apply(&[key]).await.unwrap();
    }

    pub(super) async fn assign(&self, n: u8, rights: &[&str], group: Option<&str>) {
        let signers = [(1, PORTAL), (2, CONSOLE)];
        let what = (rights, group);
        let assignment = entry(self.now(), EntryKind::Assignment, n, what, &signers);
        self.apply(&[assignment]).await.unwrap();
    }
}

async fn assigned(world: &World) -> i64 {
    let query = "SELECT count(*) FROM guard.staff_assigned WHERE NOT ended";
    world.db.count(query).await
}

// Verifies: GRD-016.
#[tokio::test]
async fn the_list_of_the_ceremony_needs_two_custodians_and_comes_once() {
    let mut world = World::new(1_000).await;
    let (first, second) = ceremony(&mut world, &[1, 2]);
    let guard = world.guard();
    let staff = world.staff_part();
    for (one, other) in [(&first, &first), (&second, &second)] {
        let answer = guard.apply_ceremony(&staff, one, other).await;
        assert_eq!(answer, Err(EvidenceInvalid));
    }
    let answer = guard.apply_ceremony(&world.engine(), &first, &second).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    guard.apply_ceremony(&staff, &first, &second).await.unwrap();
    guard.apply_ceremony(&staff, &first, &second).await.unwrap();
    let keys = "SELECT count(*) FROM guard.staff_credential";
    assert_eq!(world.db.count(keys).await, 2);
    let (other, others) = ceremony(&mut world, &[3]);
    let answer = world.guard().apply_ceremony(&staff, &other, &others).await;
    assert_eq!(answer, Err(EvidenceInvalid));
}

// Verifies: GRD-016.
#[tokio::test]
async fn an_entry_needs_its_signatures_of_two_persons() {
    let mut world = World::new(1_000).await;
    world.founded().await;
    world.person(3).await;
    let right = ["wallet.settlement.approve"];
    let what = (&right[..], None);
    let wrong: [&[(u8, &str)]; 5] = [
        &[(1, CONSOLE)],
        &[(1, PORTAL), (1, CONSOLE)],
        &[(1, PORTAL), (2, PORTAL)],
        &[(1, PORTAL), (3, CONSOLE)],
        &[(3, PORTAL), (2, CONSOLE)],
    ];
    for signers in wrong {
        let assignment = entry(world.now(), EntryKind::Assignment, 3, what, signers);
        assert_eq!(world.apply(&[assignment]).await, Err(EvidenceInvalid));
    }
    // What stands beside the signatures is not what was signed.
    let signers = [(1, PORTAL), (2, CONSOLE)];
    let mut other = entry(world.now(), EntryKind::Assignment, 3, what, &signers);
    other.rights = vec!["wallet.guard.policy".into()];
    assert_eq!(world.apply(&[other]).await, Err(EvidenceInvalid));
    assert_eq!(assigned(&world).await, 0);
}

// Verifies: GRD-014.
#[tokio::test]
async fn what_has_ended_does_not_return_by_a_replayed_entry() {
    let mut world = World::new(1_000).await;
    world.founded().await;
    world.person(3).await;
    let right = ["wallet.settlement.approve"];
    let what = (&right[..], None);
    let signers = [(1, PORTAL), (2, CONSOLE)];
    let applied = entry(world.now(), EntryKind::Assignment, 3, what, &signers);
    world.advance(1);
    let held_back = entry(world.now(), EntryKind::Assignment, 3, what, &signers);
    world.apply(std::slice::from_ref(&applied)).await.unwrap();
    world.advance(1);
    let end = entry(
        world.now(),
        EntryKind::AssignmentEnd,
        3,
        what,
        &[(1, PORTAL)],
    );
    world.apply(&[end]).await.unwrap();
    assert_eq!(assigned(&world).await, 0);
    world.apply(&[applied]).await.unwrap();
    assert_eq!(world.apply(&[held_back]).await, Err(EvidenceInvalid));
    assert_eq!(assigned(&world).await, 0);
}

// Verifies: GRD-016.
#[tokio::test]
async fn an_administrator_of_the_guard_waits_also_in_the_database() {
    let mut world = World::new(1_000).await;
    world.founded().await;
    world.person(3).await;
    world
        .assign(3, &["wallet.guard.policy"], Some("guard"))
        .await;
    let soon = "SELECT count(*) FROM guard.staff_assigned WHERE acts_from < $1";
    let row = world
        .db
        .owner
        .query_one(
            soon,
            &[&i64::try_from(after(noon(), DAY).as_millis()).unwrap()],
        )
        .await
        .unwrap();
    assert_eq!(row.get::<_, i64>(0), 0);
    world.ask(&world.request(1, 1)).await.ok();
    let module = world.db.as_module().await;
    for sql in [
        "INSERT INTO guard.staff_assigned (staff, kind, name, first_day, last_day, acts_from) \
         VALUES ('x', 'group', 'guard', '2026-01-01', '2027-01-01', 0)",
        "UPDATE guard.staff_assigned SET acts_from = 0",
        "DELETE FROM guard.staff_assigned",
        "DELETE FROM guard.staff_gone",
        "DELETE FROM guard.staff_content",
    ] {
        assert!(module.batch_execute(sql).await.is_err(), "{sql}");
    }
}
