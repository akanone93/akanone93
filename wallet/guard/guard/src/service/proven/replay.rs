// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One entry of the chain, checked as it was checked when it came.

use proofs::{Hash, Instant, StaffKeys, Statement, Stop, StopAction, Word as _};
use tokio_postgres::Row;

use super::{Entered, Proven, Version, unproven};
use crate::home::Desk;
use crate::refusal::GuardError;
use crate::request::StaffSignature;
use crate::service::releases::ReleaseChange;
use crate::service::{Clock, DestinationGrant, Guard, Signer};
use crate::staff::entries::{StaffEntry, Taking, take_ceremony};
use crate::store::journal::{self, Field};
use crate::store::{self, Fault};

/// The registers: whether their entries add power and so count only under the seal, and the
/// name under which one that does not prove itself is reported.
const REGISTERS: [(&str, bool, &str); 11] = [
    ("approval_key", true, "approval_key"),
    ("staff_ceremony", true, "staff_ceremony"),
    ("staff_entry", true, "staff_entry"),
    ("release", false, "release"),
    ("policy", true, "policy"),
    ("policy_objection", false, "policy_objection"),
    ("mandate", true, "mandate"),
    ("destination", true, "destination"),
    ("lift", true, "stop"),
    ("stop", false, "stop"),
    ("", false, "journal"),
];

pub(super) struct Entry {
    pub(super) n: u64,
    pub(super) register: String,
    name: String,
    digest: [u8; 32],
    pub(super) proof: Option<Vec<u8>>,
    pub(super) hash: [u8; 32],
}

impl Entry {
    pub(super) fn read(row: &Row) -> Result<Self, Fault> {
        let n: i64 = row.try_get(0)?;
        Ok(Self {
            n: store::unsigned(n)?,
            register: row.try_get(1)?,
            name: row.try_get(2)?,
            digest: *store::hash(row.try_get(3)?)?.as_bytes(),
            proof: row.try_get(4)?,
            hash: *store::hash(row.try_get(5)?)?.as_bytes(),
        })
    }

    /// Whether its hash follows from the one before and from what it says.
    pub(super) fn links(&self, before: &[u8; 32]) -> bool {
        let named = format!("{}\n{}\n", self.register, self.name);
        let bytes = [before.as_slice(), named.as_bytes(), &self.digest].concat();
        Hash::of(&bytes).as_bytes() == &self.hash
    }

    fn proof<T: Field>(&self) -> Option<T> {
        journal::unpack(self.proof.as_deref()?).ok()
    }

    fn register(&self) -> (bool, &'static str) {
        let found = REGISTERS.iter().find(|one| one.0 == self.register);
        found.map_or((false, "journal"), |one| (one.1, one.2))
    }

    /// An approval of a release adds power; its end does not.
    pub(super) fn adds(&self) -> Result<bool, Fault> {
        if self.register != "release" {
            return Ok(self.register().0);
        }
        let (_, change) = self.proof::<(Instant, ReleaseChange)>().ok_or(Fault)?;
        Ok(!change.ended)
    }
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Checks one entry as it was checked when it came, and takes what it says.
    pub(super) fn replay(&self, proven: &mut Proven, entry: &Entry) -> Result<(), GuardError> {
        let taken = match entry.register.as_str() {
            "approval_key" => key(proven, entry),
            "ended_key" => {
                proven.ended.insert(entry.name.clone());
                Some(())
            }
            "quiet" => entry.proof::<Instant>().map(|since| {
                let held = proven.reported.entry(entry.name.clone()).or_insert(since);
                *held = (*held).max(since);
            }),
            "waiting" => entry
                .proof()
                .map(|since| proven.held.push((since, entry.n))),
            "staff_ceremony" => self.ceremony(proven, entry),
            "staff_entry" => self.entries(proven, entry),
            "release" => self.release(proven, entry),
            "policy" => self.policy(proven, entry),
            "policy_objection" => self.objection(proven, entry),
            "mandate" => mandate(proven, entry),
            "mandate_end" => {
                proven.ended_mandates.insert(entry.name.clone());
                Some(())
            }
            "destination" => self.destined(proven, entry),
            "destination_end" => {
                proven.ended_destinations.insert(entry.name.clone());
                Some(())
            }
            "stop" | "lift" => self.order(proven, entry),
            #[cfg(test)]
            "fixture_key" | "fixture_release" | "fixture_policy" => fixtures::take(proven, entry),
            _ => None,
        };
        taken.ok_or_else(|| unproven(entry.register().1, &entry.name))
    }

    fn ceremony(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let (now, first, second) = entry.proof::<(Instant, String, String)>()?;
        let custodians = &self.home.custodians;
        let desk = Desk::new(&self.home, now);
        let second = Statement::received(second);
        let expected = desk.expected(&custodians.identity);
        let unused = Statement::received(first)
            .verify_both::<StaffKeys>(&second, &expected, &custodians.keys)
            .ok()?;
        let register = unused.entry();
        let list = unused.use_once(register.entered()).ok()?;
        if !proven.staff.credentials.is_empty() {
            return None;
        }
        take_ceremony(&mut proven.staff, list.body(), now)?;
        proven.ceremony.insert(list.body().n, list.payload_hash());
        Some(())
    }

    fn entries(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let (now, wait, entries) = entry.proof::<(Instant, u64, Vec<StaffEntry>)>()?;
        let mut taking = Taking::new(self.home.when(now), wait);
        for one in entries {
            let content = Hash::of(one.signatures.first()?.content.as_bytes());
            if !proven.contents.insert(*content.as_bytes()) {
                return None;
            }
            for (kind, name) in crate::service::staff::named(&one) {
                let held = (one.staff.write(), kind.to_owned(), name.to_owned());
                if one.kind == crate::staff::entries::EntryKind::AssignmentEnd {
                    proven.withdrawn.insert(held, now);
                }
            }
            taking.take(&mut proven.staff, &one)?;
        }
        Some(())
    }

    fn release(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let (now, change) = entry.proof::<(Instant, ReleaseChange)>()?;
        self.signed(&proven.staff, &change, now).ok()?;
        let digest = change.digest.as_str();
        if digest != entry.name {
            return None;
        }
        let languages = change.languages.iter().map(proofs::Word::write).collect();
        let held = proven.releases.entry(digest.to_owned());
        let held = held.or_insert((languages, change.ended));
        held.1 |= change.ended;
        Some(())
    }

    fn policy(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let (now, content, signatures) = entry.proof::<(Instant, String, Vec<StaffSignature>)>()?;
        let [first, second] = signatures.as_slice() else {
            return None;
        };
        let (effective, loosens) = self.judged(proven, &content, (first, second), now)?;
        let version = u32::try_from(proven.policies.len()).ok()?.checked_add(1)?;
        if entry.name != version.to_string() {
            return None;
        }
        let held = Version {
            content,
            effective,
            loosens,
            objected: false,
        };
        proven.policies.insert(version, held);
        Some(())
    }

    fn objection(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let (now, signature) = entry.proof::<(Instant, StaffSignature)>()?;
        let version: u32 = entry.name.parse().ok()?;
        let signer = self.administrator(&proven.staff, &signature, now).ok()?;
        let held = proven.policies.get_mut(&version)?;
        let pending = held.loosens && held.effective > now;
        if !pending || !signer.objects_to(version, &held.content) {
            return None;
        }
        held.objected = true;
        Some(())
    }

    fn destined(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let proof = entry.proof::<(Instant, u64, DestinationGrant)>()?;
        let held = self.destination_entry(&proven.staff, proof).ok()?;
        (held.entry.id == entry.name).then_some(())?;
        let entered = proven.destinations.insert(entry.name.clone(), held);
        entered.is_none().then_some(())
    }

    fn order(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let n: u64 = entry.name.parse().ok()?;
        let (number, statement, scope, what, level, until) = if entry.register == "lift" {
            let proof = entry.proof::<(Instant, String, Vec<StaffSignature>)>();
            let (now, statement, signatures) = proof?;
            let order = self.lifted(&proven.staff, &statement, &signatures, now);
            let order = order.ok()?;
            let what = "lift".to_owned();
            (order.n, statement, order.scope, what, order.level, None)
        } else {
            let (now, statement) = entry.proof::<(Instant, String)>()?;
            let mut desk = Desk::new(&self.home, now);
            let stop = desk.open::<Stop>(&statement, &self.home.watch, false)?;
            let body = stop.body();
            let StopAction::Restrict(order) = &body.action else {
                return None;
            };
            let until = body.until.map(store::millis).transpose().ok()?;
            let what = order.restriction.write();
            (
                body.n,
                statement,
                order.scope.clone(),
                what,
                order.level,
                until,
            )
        };
        let level = level.map(|level| level.write());
        let row = (statement, scope.write(), what, level, until);
        (number == n).then_some(())?;
        proven.stops.insert(n, row).is_none().then_some(())
    }
}

/// `thumbprint party millis`: enough to know whose key it is without reading its proof.
fn key(proven: &mut Proven, entry: &Entry) -> Option<()> {
    let mut parts = entry.name.splitn(3, ' ');
    let (thumb, whose) = (parts.next()?, parts.next()?);
    let since = Instant::from_millis(parts.next()?.parse().ok()?).ok()?;
    let added = proven.added_keys.entry(whose.to_owned()).or_insert(since);
    *added = (*added).max(since);
    let one = entered(entry, whose, since);
    proven
        .keys
        .insert(thumb.to_owned(), one)
        .is_none()
        .then_some(())
}

/// `mandate party`: its evidence is read and checked when it is used.
fn mandate(proven: &mut Proven, entry: &Entry) -> Option<()> {
    let (id, party) = entry.name.split_once(' ')?;
    let one = entered(entry, party, Instant::from_millis(0).ok()?);
    proven
        .mandates
        .insert(id.to_owned(), one)
        .is_none()
        .then_some(())
}

fn entered(entry: &Entry, party: &str, at: Instant) -> Entered {
    Entered {
        n: entry.n,
        party: party.to_owned(),
        at,
        proof: Hash::from(entry.digest),
    }
}

#[cfg(test)]
#[path = "../../tests/replay_fixtures.rs"]
mod fixtures;
