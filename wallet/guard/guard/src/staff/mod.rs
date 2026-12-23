// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The guard's own list of staff keys and rights, and the check of their signatures.

pub(crate) mod ceremony;
pub(crate) mod entries;

use std::collections::BTreeSet;

use proofs::{Date, Instant, StaffContent, StaffKind};

use crate::home::Origins;
use crate::request::StaffSignature;
use crate::time::day_of;
use ceremony::{Place, signed_at};

/// The group of the administrators of guard and PIN service.
pub(crate) const GUARD_GROUP: &str = "guard";

/// Sign a policy of the guard, or object to one.
pub(crate) const POLICY: &str = "wallet.guard.policy";
/// Prepare, approve or end a payout destination of the institution.
pub(crate) const DESTINATION: &str = "wallet.guard.destination";
/// Sign a lift or a wider level.
pub(crate) const LIFT: &str = "wallet.watch.lift";
/// Prepare and approve entries of the approved list of releases.
pub(crate) const RELEASE_EDIT: &str = "wallet.config.edit";
pub(crate) const RELEASE_APPROVE: &str = "wallet.config.approve";
/// Administer persons and their keys.
pub(crate) const PERSONS: &str = "wallet.staff.administer";
/// Prepare and sign roles and assignments.
pub(crate) const RIGHTS: &str = "wallet.staff.rights";

/// A security key of a person of the staff.
#[derive(Clone)]
pub(crate) struct Credential {
    pub(crate) staff: String,
    pub(crate) id: Vec<u8>,
    pub(crate) public: Vec<u8>,
    pub(crate) first_day: Date,
    pub(crate) last_day: Date,
    pub(crate) acts_from: Instant,
    pub(crate) ended: bool,
    /// It came with the list of a key ceremony.
    pub(crate) by_ceremony: bool,
}

/// A right, or the membership in a group, that was assigned to a person.
#[derive(Clone)]
pub(crate) struct Assigned {
    pub(crate) staff: String,
    pub(crate) right: Right,
    pub(crate) first_day: Date,
    pub(crate) last_day: Date,
    pub(crate) acts_from: Instant,
    pub(crate) ended: bool,
}

/// What can be assigned.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Right {
    /// A permission of the documents.
    Permission(String),
    /// A group of administrators.
    Group(String),
}

/// The whole list, with what has ended: an entry that has ended never returns.
#[derive(Clone, Default)]
pub(crate) struct StaffList {
    pub(crate) credentials: Vec<Credential>,
    pub(crate) assigned: Vec<Assigned>,
    /// Persons who have ended for good.
    pub(crate) gone: BTreeSet<String>,
}

/// One signature that was found genuine.
pub(crate) struct Signed {
    pub(crate) staff: String,
    pub(crate) place: Place,
    public: Vec<u8>,
    pub(crate) content: StaffContent,
}

/// A moment, with the beginning of the business day and the places at which staff sign.
#[derive(Clone, Copy)]
pub(crate) struct When<'a> {
    pub(crate) now: Instant,
    pub(crate) day_begins: u64,
    pub(crate) origins: &'a Origins,
}

impl StaffList {
    /// Whether the list has ever held this person.
    pub(crate) fn knows(&self, staff: &str) -> bool {
        self.gone.contains(staff)
            || self.credentials.iter().any(|key| key.staff == staff)
            || self.assigned.iter().any(|entry| entry.staff == staff)
    }

    /// Whether the person has this right, or belongs to this group, at this moment.
    pub(crate) fn may(&self, staff: &str, right: &Right, when: When<'_>) -> bool {
        let Some(today) = day_of(when.now, when.day_begins) else {
            return false;
        };
        !self.gone.contains(staff)
            && self.assigned.iter().any(|entry| {
                entry.staff == staff
                    && entry.right == *right
                    && !entry.ended
                    && entry.acts_from <= when.now
                    && entry.first_day <= today
                    && today <= entry.last_day
            })
    }

    /// Whether the person has this permission.
    ///
    /// The list of a key ceremony names keys and no rights, and every right needs the signatures
    /// of two access administrators. While fewer than two persons have been assigned this work,
    /// the persons of a ceremony do it, whom two custodians have named.
    pub(crate) fn has(&self, staff: &str, permission: &str, when: When<'_>) -> bool {
        let right = Right::Permission(permission.to_owned());
        if self.may(staff, &right, when) {
            return true;
        }
        let administers = permission == PERSONS || permission == RIGHTS;
        let by_ceremony = || {
            self.credentials
                .iter()
                .any(|key| key.staff == staff && key.by_ceremony && !key.ended)
        };
        administers && !self.gone.contains(staff) && by_ceremony() && {
            let holders: BTreeSet<&str> = self
                .assigned
                .iter()
                .map(|entry| entry.staff.as_str())
                .filter(|other| self.may(other, &right, when))
                .collect();
            holders.len() < 2
        }
    }

    /// Checks one signature: a key of the list that may be used now, over a content that counts
    /// now.
    pub(crate) fn check(&self, signature: &StaffSignature, when: When<'_>) -> Option<Signed> {
        let today = day_of(when.now, when.day_begins)?;
        let content = StaffContent::read(signature.content.as_bytes()).ok()?;
        if when.now < content.not_before || when.now >= content.expires {
            return None;
        }
        let key = self.credentials.iter().find(|key| {
            key.id == signature.credential
                && !key.ended
                && !self.gone.contains(&key.staff)
                && key.acts_from <= when.now
                && key.first_day <= today
                && today <= key.last_day
        })?;
        let place = signed_at(signature, &content, &key.public, when.origins)?;
        Some(Signed {
            staff: key.staff.clone(),
            place,
            public: key.public.clone(),
            content,
        })
    }

    /// Checks that two different persons have signed the same content: the first with a right to
    /// prepare it, the second with the right to approve it. More signatures than two are refused,
    /// so that nobody can hide which one has approved.
    pub(crate) fn check_two(
        &self,
        signatures: &[StaffSignature],
        (prepares, approves): (&[&str], &str),
        when: When<'_>,
    ) -> Option<Two> {
        let [first, second] = signatures else {
            return None;
        };
        let (first, second) = (self.check(first, when)?, self.check(second, when)?);
        let fits = first.content == second.content
            && first.staff != second.staff
            && first.public != second.public
            && prepares
                .iter()
                .any(|right| self.has(&first.staff, right, when))
            && self.has(&second.staff, approves, when);
        fits.then(|| Two {
            in_console: second.place == Place::Console,
            both_in_console: first.place == Place::Console && second.place == Place::Console,
            signers: [first.staff, second.staff],
            content: first.content,
        })
    }
}

/// Two genuine signatures of two persons over one content.
pub(crate) struct Two {
    pub(crate) content: StaffContent,
    pub(crate) signers: [String; 2],
    /// The approving one was given in the safety console.
    pub(crate) in_console: bool,
    pub(crate) both_in_console: bool,
}

impl Two {
    /// Whether both have signed this complete content, for this kind and object.
    pub(crate) fn are_for(&self, kind: StaffKind, reference: &str, complete: &str) -> bool {
        self.content.kind == kind
            && self.content.reference.as_str() == reference
            && self.content.compare(complete.as_bytes()).is_ok()
    }
}
