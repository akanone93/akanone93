// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How an entry gets into the list of staff keys: each kind with the signatures that the contract
//! names for it (`contracts/proofs.md` §4). The guard checks every one itself.

use std::collections::BTreeSet;

use proofs::{Date, Instant, StaffId, StaffKeys, StaffKind, Word as _};

use super::{Assigned, Credential, GUARD_GROUP, PERSONS, RIGHTS, Right, StaffList, When};
use crate::canonical::{Sheet, base64url};
use crate::request::StaffSignature;
use crate::time::after;
use crate::time::day_of;

/// What an entry of the staff key list says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryKind {
    /// One of the first two keys of a person whom the list has never held.
    FirstKey,
    /// A further key of a person.
    FurtherKey,
    /// Rights, or the membership in a group.
    Assignment,
    /// The end of a key.
    KeyEnd,
    /// The end of rights, or of the membership in a group.
    AssignmentEnd,
    /// The end of a person.
    PersonEnd,
}

/// One entry of the staff key list with its signatures.
#[derive(Clone)]
pub struct StaffEntry {
    /// What it says.
    pub kind: EntryKind,
    /// The person.
    pub staff: StaffId,
    /// The credential; none for an assignment and the end of a person.
    pub credential: Option<Vec<u8>>,
    /// Its public key, an uncompressed point of P-256; only for a new key.
    pub public_key: Option<Vec<u8>>,
    /// The rights that are assigned or end.
    pub rights: Vec<String>,
    /// The group of administrators.
    pub group: Option<String>,
    /// First day; only for a new key or an assignment.
    pub first_day: Option<Date>,
    /// Last day; only for a new key or an assignment.
    pub last_day: Option<Date>,
    /// The signatures that the kind asks for; the first is that of the one who prepared.
    pub signatures: Vec<StaffSignature>,
}

impl StaffEntry {
    /// The complete content whose hash the signatures name in `digest`: the members of the
    /// interface in canonical form.
    ///
    /// # Errors
    /// The refusal of the canonical form, for example for an empty value.
    pub fn complete(&self) -> Result<String, proofs::Refusal> {
        let kind = match self.kind {
            EntryKind::FirstKey => "first_key",
            EntryKind::FurtherKey => "further_key",
            EntryKind::Assignment => "assignment",
            EntryKind::KeyEnd => "key_end",
            EntryKind::AssignmentEnd => "assignment_end",
            EntryKind::PersonEnd => "person_end",
        };
        let bytes = |bytes: &Option<Vec<u8>>| bytes.as_ref().map(|bytes| base64url(bytes));
        let day = |day: Option<Date>| day.map(|day| day.write());
        Sheet::default()
            .text("kind", kind)
            .text("staff_id", self.staff.write())
            .maybe("credential", bytes(&self.credential))
            .maybe("public_key", bytes(&self.public_key))
            .list("rights", self.rights.clone())
            .maybe("group", self.group.clone())
            .maybe("first_day", day(self.first_day))
            .maybe("last_day", day(self.last_day))
            .write()
    }

    fn assigned(&self) -> Vec<Right> {
        let rights = self.rights.iter().cloned().map(Right::Permission);
        rights
            .chain(self.group.iter().cloned().map(Right::Group))
            .collect()
    }

    fn days(&self) -> Option<(Date, Date)> {
        let days = (self.first_day?, self.last_day?);
        (days.0 <= days.1).then_some(days)
    }
}

/// How long new entries wait, and which persons are new within this request.
pub struct Taking<'a> {
    /// The moment.
    pub when: When<'a>,
    /// How long a loosening waits.
    pub loosen_wait: u64,
    /// Persons whom the list has not held before this request, once for each first key.
    pub new: Vec<String>,
    /// Until when entries for the group of the guard wait.
    pub guard_waits: Option<Instant>,
}

impl<'a> Taking<'a> {
    /// Entries of one request at this moment.
    #[must_use]
    pub const fn new(when: When<'a>, loosen_wait: u64) -> Self {
        Self {
            when,
            loosen_wait,
            new: Vec::new(),
            guard_waits: None,
        }
    }

    /// Adds one entry to the list, or nothing if one signature is missing or wrong.
    pub fn take(&mut self, list: &mut StaffList, entry: &StaffEntry) -> Option<()> {
        match entry.kind {
            EntryKind::FirstKey | EntryKind::FurtherKey => self.key(list, entry),
            EntryKind::Assignment => self.assignment(list, entry),
            EntryKind::KeyEnd | EntryKind::AssignmentEnd | EntryKind::PersonEnd => {
                self.end(list, entry)
            }
        }
    }

    fn key(&mut self, list: &mut StaffList, entry: &StaffEntry) -> Option<()> {
        let staff = entry.staff.write();
        let (id, public) = (entry.credential.clone()?, entry.public_key.clone()?);
        let days = entry.days()?;
        // The library knows the form of a key of the list and whether its point is genuine.
        proofs::StaffKey::new(entry.staff.clone(), &id, &public, days).ok()?;
        let known = |key: &Credential| key.id == id || key.public == public;
        let empty = entry.rights.is_empty() && list.credentials.iter().all(|key| !known(key));
        if !empty || list.gone.contains(&staff) {
            return None;
        }
        let (kind, reference) = (StaffKind::Access, staff.as_str());
        let complete = entry.complete().ok()?;
        if entry.kind == EntryKind::FirstKey {
            let before = self.new.iter().filter(|new| **new == staff).count();
            if before >= 2 || (before == 0 && list.knows(&staff)) {
                return None;
            }
            let two = list.check_two(&entry.signatures, (&[PERSONS], PERSONS), self.when)?;
            two.are_for(kind, reference, &complete).then_some(())?;
            self.new.push(staff.clone());
        } else {
            let [first, second] = entry.signatures.as_slice() else {
                return None;
            };
            let first = list.check(first, self.when)?;
            let second = list.check(second, self.when)?;
            let own = |one: &str, other: &str| {
                one == staff && other != staff && list.has(other, PERSONS, self.when)
            };
            let fits = first.content == second.content
                && first.content.kind == kind
                && first.content.reference.as_str() == reference
                && first.content.compare(complete.as_bytes()).is_ok()
                && (own(&first.staff, &second.staff) || own(&second.staff, &first.staff));
            fits.then_some(())?;
        }
        let administers = Right::Group(GUARD_GROUP.to_owned());
        let guards = entry.group.as_deref() == Some(GUARD_GROUP)
            || list
                .assigned
                .iter()
                .any(|other| other.staff == staff && other.right == administers && !other.ended);
        list.credentials.push(Credential {
            staff,
            id,
            public,
            first_day: days.0,
            last_day: days.1,
            acts_from: self.acts_from(guards),
            ended: false,
            by_ceremony: false,
        });
        Some(())
    }

    /// Every assignment waits: `staff.loosenWait` is not known here, and `guard.loosenWait` is at
    /// least a day.
    fn assignment(&mut self, list: &mut StaffList, entry: &StaffEntry) -> Option<()> {
        let staff = entry.staff.write();
        let (first_day, last_day) = entry.days()?;
        let rights = entry.assigned();
        if rights.is_empty() || entry.credential.is_some() || entry.public_key.is_some() {
            return None;
        }
        let two = list.check_two(&entry.signatures, (&[RIGHTS], RIGHTS), self.when)?;
        let genuine = two.in_console
            && two.are_for(StaffKind::Access, &staff, &entry.complete().ok()?)
            && !list.gone.contains(&staff);
        genuine.then_some(())?;
        let guards = rights.iter().any(|right| match right {
            Right::Group(group) => group == GUARD_GROUP,
            Right::Permission(name) => name.starts_with("wallet.guard."),
        });
        self.acts_from(guards);
        for right in rights {
            list.assigned.push(Assigned {
                staff: staff.clone(),
                right,
                first_day,
                last_day,
                acts_from: after(self.when.now, self.loosen_wait),
                ended: false,
            });
        }
        Some(())
    }

    /// Taking away needs one person and acts at once.
    fn end(&self, list: &mut StaffList, entry: &StaffEntry) -> Option<()> {
        let staff = entry.staff.write();
        let [signature] = entry.signatures.as_slice() else {
            return None;
        };
        let signed = list.check(signature, self.when)?;
        let genuine = signed.content.kind == StaffKind::Access
            && signed.content.reference.as_str() == staff
            && signed
                .content
                .compare(entry.complete().ok()?.as_bytes())
                .is_ok();
        genuine.then_some(())?;
        let may = |right| list.has(&signed.staff, right, self.when);
        match entry.kind {
            EntryKind::KeyEnd if may(PERSONS) || signed.staff == staff => {
                let id = entry.credential.as_ref()?;
                let key = list
                    .credentials
                    .iter_mut()
                    .find(|key| key.staff == staff && key.id == *id)?;
                key.ended = true;
            }
            EntryKind::AssignmentEnd if may(RIGHTS) => {
                let ends: BTreeSet<Right> = entry.assigned().into_iter().collect();
                self.end_unheld(list, &staff, &ends)?;
                for held in &mut list.assigned {
                    held.ended |= held.staff == staff && ends.contains(&held.right);
                }
            }
            EntryKind::PersonEnd if may(PERSONS) => {
                list.gone.insert(staff);
            }
            _ => return None,
        }
        Some(())
    }

    /// The end of a right that a holder of the ceremony has only by the ceremony is kept too.
    fn end_unheld(&self, list: &mut StaffList, staff: &str, ends: &BTreeSet<Right>) -> Option<()> {
        let ceremony = |key: &Credential| key.staff == staff && key.by_ceremony;
        if !list.credentials.iter().any(ceremony) {
            return Some(());
        }
        let today = day_of(self.when.now, self.when.day_begins)?;
        for right in ends {
            let held = |one: &Assigned| one.staff == staff && one.right == *right;
            if !list.assigned.iter().any(held) {
                list.assigned.push(Assigned {
                    staff: staff.to_owned(),
                    right: right.clone(),
                    first_day: today,
                    last_day: today,
                    acts_from: after(self.when.now, self.loosen_wait),
                    ended: true,
                });
            }
        }
        Some(())
    }

    fn acts_from(&mut self, guards: bool) -> Instant {
        if !guards {
            return self.when.now;
        }
        let from = after(self.when.now, self.loosen_wait);
        self.guard_waits = Some(from);
        from
    }
}

/// Adds the keys of a key ceremony, which two custodians have signed. A key that the list has held
/// before is refused with the whole list.
pub fn take_ceremony(list: &mut StaffList, keys: &StaffKeys, now: Instant) -> Option<()> {
    for key in &keys.keys {
        let staff = key.staff().write();
        let known = list
            .credentials
            .iter()
            .any(|other| other.id == key.credential() || other.public == key.public());
        if known || list.gone.contains(&staff) {
            return None;
        }
        list.credentials.push(Credential {
            staff,
            id: key.credential().to_vec(),
            public: key.public().to_vec(),
            first_day: key.first_day(),
            last_day: key.last_day(),
            acts_from: now,
            ended: false,
            by_ceremony: true,
        });
    }
    Some(())
}
