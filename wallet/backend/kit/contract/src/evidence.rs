// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a caller has shown, as types that only a check builds.
//!
//! The functions named `proven` are for the request layer, which has checked the proof itself,
//! and for tests. `wallet/clippy.toml` refuses them everywhere else.

use core::fmt;
use std::collections::BTreeSet;

use kit_ids::{ApprovalId, PartyId, SessionId, StaffId};

use crate::{Approval, Code, EntityRef, Hash, PersonalText};

/// A signed-in person: the session token in the pass of the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    id: SessionId,
    party: PartyId,
    phone_key: Hash,
}

impl Session {
    /// A session whose token and pass were checked. For the request layer only.
    #[must_use]
    pub const fn proven(id: SessionId, party: PartyId, phone_key: Hash) -> Self {
        Self {
            id,
            party,
            phone_key,
        }
    }

    /// The session.
    #[must_use]
    pub const fn id(&self) -> SessionId {
        self.id
    }

    /// Who has signed in.
    #[must_use]
    pub const fn party(&self) -> PartyId {
        self.party
    }

    /// The thumbprint of the key that signs each pass.
    #[must_use]
    pub const fn phone_key(&self) -> &Hash {
        &self.phone_key
    }
}

/// How strongly a person has approved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    /// One approval of exactly this content.
    Approve,
    /// With a second factor or a second person.
    ApprovePlus,
}

/// A checked approval of one content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approved {
    id: ApprovalId,
    strength: Strength,
    act: Code,
    content: Hash,
}

impl Approved {
    /// An approval whose signature was checked, with the act of its content; for the act
    /// `change` with subject and type, as `change:<subject>:<type>`. For the request layer only.
    #[must_use]
    pub const fn proven(id: ApprovalId, strength: Strength, act: Code, content: Hash) -> Self {
        Self {
            id,
            strength,
            act,
            content,
        }
    }

    /// The approval.
    #[must_use]
    pub const fn id(&self) -> ApprovalId {
        self.id
    }

    /// How strongly the person has approved.
    #[must_use]
    pub const fn strength(&self) -> Strength {
        self.strength
    }

    /// What the person has confirmed.
    #[must_use]
    pub const fn act(&self) -> &Code {
        &self.act
    }

    /// The hash of the content that the person has seen. The module compares it with its own.
    #[must_use]
    pub const fn content(&self) -> &Hash {
        &self.content
    }
}

/// What persons of the staff have signed: one signature, or two of different persons.
#[derive(Clone, PartialEq, Eq)]
pub struct Signed {
    staff: StaffId,
    second: Option<StaffId>,
    permissions: BTreeSet<Code>,
    reason: Option<PersonalText>,
}

impl Signed {
    /// The request of one person with the permissions that the signed lists give. For the
    /// request layer only.
    #[must_use]
    pub fn proven(staff: StaffId, permissions: impl IntoIterator<Item = Code>) -> Self {
        Self {
            staff,
            second: None,
            permissions: permissions.into_iter().collect(),
            reason: None,
        }
    }

    /// The same with the checked signature of a second person; nothing for the same person. For
    /// the request layer only.
    #[must_use]
    pub fn proven_twice(mut self, second: StaffId) -> Option<Self> {
        (second != self.staff).then(|| {
            self.second = Some(second);
            self
        })
    }

    /// The same with the written reason, which goes to the audit trail and nowhere else.
    #[must_use]
    pub fn with_reason(mut self, reason: PersonalText) -> Self {
        self.reason = Some(reason);
        self
    }

    /// The person who asks.
    #[must_use]
    pub const fn staff(&self) -> StaffId {
        self.staff
    }

    /// The second person who has signed.
    #[must_use]
    pub const fn second(&self) -> Option<StaffId> {
        self.second
    }

    /// Whether the persons hold this permission.
    #[must_use]
    pub fn holds(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p.as_str() == permission)
    }

    /// The written reason, for the audit trail.
    #[must_use]
    pub const fn reason(&self) -> Option<&PersonalText> {
        self.reason.as_ref()
    }
}

/// For whom a person acts, with the right that was checked with `party.CheckRight`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActingFor {
    whom: EntityRef,
    rights: BTreeSet<Code>,
}

impl ActingFor {
    /// A right that was checked. For the request layer only.
    #[must_use]
    pub fn proven(whom: EntityRef, rights: impl IntoIterator<Item = Code>) -> Self {
        Self {
            whom,
            rights: rights.into_iter().collect(),
        }
    }

    /// The party, company, shop or outlet.
    #[must_use]
    pub const fn whom(&self) -> &EntityRef {
        &self.whom
    }

    /// Whether the person holds this right there.
    #[must_use]
    pub fn holds(&self, right: &str) -> bool {
        self.rights.iter().any(|r| r.as_str() == right)
    }
}

/// A confirmation that a module has kept with its own record, to hand it on to the part that
/// asks who has confirmed. It is no [`Approved`] and no [`Evidence`]: it meets no demand for an
/// approval.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct KeptApproval {
    /// Who has confirmed.
    pub party: PartyId,
    /// The approval.
    pub approval: ApprovalId,
    /// Hash of the content that the person has confirmed.
    pub content: [u8; 32],
}

impl fmt::Debug for KeptApproval {
    /// Shows the kind only.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeptApproval(..)")
    }
}

/// Whether these are confirmations of different persons, with different approvals, of one
/// content.
pub(crate) fn distinct_of_one_content(all: &[KeptApproval]) -> bool {
    let parties: BTreeSet<PartyId> = all.iter().map(|one| one.party).collect();
    let approvals: BTreeSet<ApprovalId> = all.iter().map(|one| one.approval).collect();
    let content = all.first().map(|one| one.content);
    !all.is_empty()
        && all.iter().all(|one| Some(one.content) == content)
        && parties.len() == all.len()
        && approvals.len() == all.len()
}

/// Everything that a caller has shown for one request.
#[derive(Clone, PartialEq, Eq)]
pub enum Evidence {
    /// Nothing: nobody has signed in, or a program asks.
    Nothing,
    /// A signed-in person.
    Session(Session),
    /// A signed-in person who has approved exactly this content.
    Approval(Session, Approved),
    /// Persons of the staff.
    Staff(Signed),
    /// The confirmation of this person, which a module hands on with its request.
    HandedOn(PartyId, Approved),
}

impl Evidence {
    /// The session of a person outside the staff.
    #[must_use]
    pub const fn session(&self) -> Option<&Session> {
        match self {
            Self::Session(session) | Self::Approval(session, _) => Some(session),
            Self::Nothing | Self::Staff(_) | Self::HandedOn(..) => None,
        }
    }

    /// The approval of a person outside the staff.
    #[must_use]
    pub const fn approval(&self) -> Option<&Approved> {
        match self {
            Self::Approval(_, approved) | Self::HandedOn(_, approved) => Some(approved),
            Self::Nothing | Self::Session(_) | Self::Staff(_) => None,
        }
    }

    /// What persons of the staff have signed.
    #[must_use]
    pub const fn signed(&self) -> Option<&Signed> {
        match self {
            Self::Staff(signed) => Some(signed),
            Self::Nothing | Self::Session(_) | Self::Approval(..) | Self::HandedOn(..) => None,
        }
    }

    /// Whether this is at least what the words ask for. Permission and act are compared by the
    /// check of the declaration, which knows their names.
    pub(crate) fn meets(&self, needs: &[Approval]) -> bool {
        needs.iter().all(|word| match word {
            Approval::None => true,
            Approval::Session => self.session().is_some() || self.signed().is_some(),
            Approval::Approve => self.approval().is_some(),
            Approval::ApprovePlus => self
                .approval()
                .is_some_and(|a| a.strength() == Strength::ApprovePlus),
            Approval::Permission => self.signed().is_some(),
            Approval::FourEyes => self.signed().is_some_and(|s| s.second().is_some()),
            Approval::Reason => self.signed().is_some_and(|s| s.reason().is_some()),
        })
    }

    /// The words that describe exactly this evidence.
    #[cfg(feature = "fake")]
    pub(crate) fn words(&self) -> Vec<Approval> {
        match self {
            Self::Nothing => vec![Approval::None],
            Self::Session(_) => vec![Approval::Session],
            Self::Approval(_, approved) | Self::HandedOn(_, approved) => {
                vec![match approved.strength() {
                    Strength::Approve => Approval::Approve,
                    Strength::ApprovePlus => Approval::ApprovePlus,
                }]
            }
            Self::Staff(signed) => {
                let first = match signed.second() {
                    Some(_) => Approval::FourEyes,
                    None => Approval::Permission,
                };
                let reason = signed.reason().map(|_| Approval::Reason);
                core::iter::once(first).chain(reason).collect()
            }
        }
    }
}

impl fmt::Debug for Evidence {
    /// Shows the kind only.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nothing => "Nothing",
            Self::Session(_) => "Session(..)",
            Self::Approval(..) => "Approval(..)",
            Self::Staff(_) => "Staff(..)",
            Self::HandedOn(..) => "HandedOn(..)",
        })
    }
}
