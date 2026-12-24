// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One entry of the chain, checked as it was checked when it came.

use proofs::{Hash, Instant, StaffKeys, Statement, Stop, StopAction, Word as _};
use tokio_postgres::Row;

use super::{Entered, Proven, Version, unproven};
use crate::home::Desk;
use crate::refusal::GuardError;
use crate::service::releases::ReleaseChange;
use crate::service::{Clock, Guard, Signer};
use crate::staff::When;
use crate::staff::entries::{Taking, take_ceremony};
use crate::store::journal::Unpack;
use crate::store::{self, Fault};

pub(super) struct Entry {
    pub(super) n: u64,
    pub(super) register: String,
    name: String,
    digest: [u8; 32],
    proof: Option<Vec<u8>>,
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

    fn proof(&self) -> Result<Unpack<'_>, Fault> {
        self.proof.as_deref().map(Unpack).ok_or(Fault)
    }

    /// An approval of a release adds power; its end does not.
    pub(super) fn adds_release(&self) -> Result<bool, Fault> {
        if self.register != "release" {
            return Ok(false);
        }
        let mut proof = self.proof()?;
        proof.at()?;
        Ok(proof.number()? == 0)
    }
}

impl<S: Signer, C: Clock> Guard<S, C> {
    pub(super) fn replay(&self, proven: &mut Proven, entry: &Entry) -> Result<(), GuardError> {
        let register = match entry.register.as_str() {
            "approval_key" => key(proven, entry).map(|()| "approval_key"),
            "ended_key" | "quiet" | "waiting" => report(proven, entry).map(|()| "quiet"),
            "staff_ceremony" => return self.ceremony(proven, entry).ok_or_else(|| alarm(entry)),
            "staff_entry" => return self.entries(proven, entry).ok_or_else(|| alarm(entry)),
            "release" => return self.release(proven, entry).ok_or_else(|| alarm(entry)),
            "policy" => return self.policy(proven, entry).ok_or_else(|| alarm(entry)),
            "policy_objection" => return self.objection(proven, entry).ok_or_else(|| alarm(entry)),
            "mandate" => mandate(proven, entry).map(|()| "mandate"),
            "mandate_end" => {
                proven.ended_mandates.insert(entry.name.clone());
                Ok("mandate")
            }
            "destination" => return self.destined(proven, entry).ok_or_else(|| alarm(entry)),
            "destination_end" => {
                proven.ended_destinations.insert(entry.name.clone());
                Ok("destination")
            }
            "stop" | "lift" => return self.order(proven, entry).ok_or_else(|| alarm(entry)),
            #[cfg(test)]
            "fixture_key" | "fixture_release" | "fixture_policy" => {
                fixture(proven, entry).map(|()| "fixture")
            }
            _ => return Err(alarm(entry)),
        };
        register.map(|_| ()).map_err(|Fault| alarm(entry))
    }

    fn when(&self, now: Instant) -> When<'_> {
        When {
            now,
            day_begins: self.home.day_begins(),
            origins: &self.home.origins,
        }
    }

    fn ceremony(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let mut proof = entry.proof().ok()?;
        let (now, first, second) = (proof.at().ok()?, proof.text().ok()?, proof.text().ok()?);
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
        let mut proof = entry.proof().ok()?;
        let (now, wait) = (proof.at().ok()?, proof.number().ok()?);
        let mut taking = Taking::new(self.when(now), wait);
        for _ in 0..proof.number().ok()? {
            let one = crate::service::staff::unpack(&mut proof).ok()?;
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
        let mut proof = entry.proof().ok()?;
        let now = proof.at().ok()?;
        let change = ReleaseChange::unpack(&mut proof).ok()?;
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
        let mut proof = entry.proof().ok()?;
        let (now, content) = (proof.at().ok()?, proof.text().ok()?);
        let signatures = proof.signatures().ok()?;
        let [first, second] = signatures.as_slice() else {
            return None;
        };
        let (effective, loosens) = self.judged(proven, &content, (first, second), now)?;
        let version = u32::try_from(proven.policies.len()).ok()?.checked_add(1)?;
        if entry.name != version.to_string() {
            return None;
        }
        proven.policies.insert(
            version,
            Version {
                content,
                effective,
                loosens,
                objected: false,
            },
        );
        Some(())
    }

    fn objection(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let mut proof = entry.proof().ok()?;
        let (now, signature) = (proof.at().ok()?, proof.signature().ok()?);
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
        let mut proof = entry.proof().ok()?;
        let held = self.destination_entry(&proven.staff, &mut proof).ok()?;
        let fits = held.entry.id == entry.name;
        fits.then_some(())?;
        let entered = proven.destinations.insert(entry.name.clone(), held);
        entered.is_none().then_some(())
    }

    fn order(&self, proven: &mut Proven, entry: &Entry) -> Option<()> {
        let mut proof = entry.proof().ok()?;
        let (now, statement) = (proof.at().ok()?, proof.text().ok()?);
        let n: u64 = entry.name.parse().ok()?;
        let (number, scope, what, level, until) = if entry.register == "lift" {
            let signatures = proof.signatures().ok()?;
            let order = self
                .lifted(&proven.staff, &statement, &signatures, now)
                .ok()?;
            (order.n, order.scope, "lift".to_owned(), order.level, None)
        } else {
            let mut desk = Desk::new(&self.home, now);
            let stop = desk.open::<Stop>(&statement, &self.home.watch, false)?;
            let body = stop.body();
            let StopAction::Restrict(order) = &body.action else {
                return None;
            };
            let until = body.until.map(store::millis).transpose().ok()?;
            let restriction = order.restriction.write();
            (body.n, order.scope.clone(), restriction, order.level, until)
        };
        let level = level.map(|level| level.write());
        let row = (statement, scope.write(), what, level, until);
        (number == n).then_some(())?;
        proven.stops.insert(n, row).is_none().then_some(())
    }
}

fn alarm(entry: &Entry) -> GuardError {
    let register = match entry.register.as_str() {
        "staff_ceremony" => "staff_ceremony",
        "staff_entry" => "staff_entry",
        "release" => "release",
        "policy" => "policy",
        "policy_objection" => "policy_objection",
        "stop" | "lift" => "stop",
        "approval_key" => "approval_key",
        "destination" => "destination",
        "mandate" => "mandate",
        _ => "journal",
    };
    unproven(register, &entry.name)
}

/// `thumbprint party millis`: enough to know whose key it is without reading its proof.
fn key(proven: &mut Proven, entry: &Entry) -> Result<(), Fault> {
    let mut parts = entry.name.splitn(3, ' ');
    let thumb = parts.next().ok_or(Fault)?;
    let whose = parts.next().ok_or(Fault)?;
    let number: u64 = parts.next().ok_or(Fault)?.parse().map_err(|_| Fault)?;
    let since = Instant::from_millis(number).map_err(|_| Fault)?;
    let added = proven.added_keys.entry(whose.to_owned()).or_insert(since);
    *added = (*added).max(since);
    let one = Entered {
        n: entry.n,
        party: whose.to_owned(),
        at: since,
        proof: Hash::from(entry.digest),
    };
    match proven.keys.insert(thumb.to_owned(), one) {
        None => Ok(()),
        Some(_) => Err(Fault),
    }
}

/// `mandate party`: its evidence is read and checked when it is used.
fn mandate(proven: &mut Proven, entry: &Entry) -> Result<(), Fault> {
    let (id, party) = entry.name.split_once(' ').ok_or(Fault)?;
    let one = Entered {
        n: entry.n,
        party: party.to_owned(),
        at: Instant::from_millis(0).map_err(|_| Fault)?,
        proof: Hash::from(entry.digest),
    };
    match proven.mandates.insert(id.to_owned(), one) {
        None => Ok(()),
        Some(_) => Err(Fault),
    }
}

/// What only takes away: the end of a key, a report, and the waiting of an hour of keys.
fn report(proven: &mut Proven, entry: &Entry) -> Result<(), Fault> {
    let mut proof = entry.proof()?;
    match entry.register.as_str() {
        "ended_key" => {
            proven.ended.insert(entry.name.clone());
        }
        "quiet" => {
            let since = proof.at()?;
            let held = proven.reported.entry(entry.name.clone()).or_insert(since);
            *held = (*held).max(since);
        }
        _ => proven.held.push((proof.at()?, entry.n)),
    }
    Ok(())
}

/// Rows that a test has put down without the ceremonies that make them. No such entry is read by
/// the program that is built.
#[cfg(test)]
fn fixture(proven: &mut Proven, entry: &Entry) -> Result<(), Fault> {
    match entry.register.as_str() {
        "fixture_key" => {
            key(proven, entry)?;
            let mut proof = entry.proof()?;
            let kind = if proof.number()? == 0 {
                "approval"
            } else {
                "phone"
            };
            let thumb = entry.name.split(' ').next().ok_or(Fault)?;
            let one = (kind, proof.vec()?);
            proven.fixtures.insert(thumb.to_owned(), one);
            Ok(())
        }
        "fixture_release" => {
            let languages = vec!["en".to_owned()];
            proven
                .releases
                .insert(entry.name.clone(), (languages, false));
            Ok(())
        }
        _ => {
            let version = Version {
                content: entry.proof()?.text()?,
                effective: Instant::from_millis(0).map_err(|_| Fault)?,
                loosens: false,
                objected: false,
            };
            proven.policies.insert(1, version);
            Ok(())
        }
    }
}
