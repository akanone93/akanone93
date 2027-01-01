// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! For whom a call is handled, until when, and for which intention.

use std::collections::BTreeSet;

use kit_ids::{ApprovalId, CellId, DeviceId, Instant, PartyId, StaffId};

use crate::evidence::{KeptApproval, Signed, distinct_of_one_content};
use crate::handed::Handed;
use crate::{
    ActingFor, Approved, Assurance, Caller, Channel, Evidence, Hash, Module, Session, UuidText,
};

/// The phone or browser of a person, as the platform asserts it. A hint, never proof of a
/// person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device {
    /// The device.
    pub id: DeviceId,
    /// How far it can be trusted.
    pub assurance: Assurance,
}

/// For whom a call is handled. Each part builds it itself from sources that it has checked
/// itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Principal {
    cell: CellId,
    channel: Channel,
    who: Who,
    /// What the request layer hands on beside the call.
    pub(crate) handed: Handed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Who {
    Person {
        role: Caller,
        evidence: Evidence,
        device: Option<Device>,
        acting_for: Option<ActingFor>,
    },
    Staff(Evidence),
    Module {
        module: Module,
        purpose: &'static str,
        evidence: Evidence,
        /// The person whose pass came along.
        person: Option<Behalf>,
        kept: Vec<KeptApproval>,
        /// The operation of the pass that came along.
        under: Option<&'static str>,
    },
    Connector(String),
    Public,
}

/// On whose behalf a module asks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Behalf {
    role: Caller,
    /// The party for which the person acts, if not for oneself.
    whom: Option<ActingFor>,
    /// Where the person has signed in.
    channel: Option<Channel>,
    device: Option<Device>,
}

impl Principal {
    /// A person who has not signed in. Nothing for a role that is no person outside the staff.
    #[must_use]
    pub fn nobody(cell: CellId, channel: Channel, role: Caller) -> Option<Self> {
        Self::shown(cell, channel, role, Evidence::Nothing)
    }

    /// A person outside the staff with a session and, where one was given, an approval. Nothing
    /// for a role that is no such person.
    #[must_use]
    pub fn person(
        cell: CellId,
        channel: Channel,
        role: Caller,
        session: Session,
        approval: Option<Approved>,
    ) -> Option<Self> {
        let evidence = match approval {
            Some(approved) => Evidence::Approval(session, approved),
            None => Evidence::Session(session),
        };
        Self::shown(cell, channel, role, evidence)
    }

    fn shown(cell: CellId, channel: Channel, role: Caller, evidence: Evidence) -> Option<Self> {
        role.is_person().then_some(Self {
            handed: Handed::NOTHING,
            cell,
            channel,
            who: Who::Person {
                role,
                evidence,
                device: None,
                acting_for: None,
            },
        })
    }

    /// Persons of the staff.
    #[must_use]
    pub const fn staff(cell: CellId, signed: Signed) -> Self {
        Self {
            handed: Handed::NOTHING,
            cell,
            channel: Channel::Ops,
            who: Who::Staff(Evidence::Staff(signed)),
        }
    }

    /// A module that acts by itself, with the operation of its own for which it does so, such
    /// as `wallet.CloseAll`. Nothing for a purpose that is not registered for this module.
    #[must_use]
    pub fn module(cell: CellId, module: Module, purpose: &str) -> Option<Self> {
        let purposes = module.purposes().iter();
        let purpose = purposes.copied().find(|known| *known == purpose)?;
        Some(Self {
            handed: Handed::NOTHING,
            cell,
            channel: Channel::System,
            who: Who::Module {
                module,
                purpose,
                evidence: Evidence::Nothing,
                person: None,
                kept: Vec::new(),
                under: None,
            },
        })
    }

    /// The same module with the confirmation of a person that its request carries, checked
    /// again by the receiving part. Changes nothing for others.
    #[must_use]
    pub fn handing_on(mut self, person: PartyId, approved: Approved) -> Self {
        if let Who::Module { evidence, .. } = &mut self.who {
            *evidence = Evidence::HandedOn(person, approved);
        }
        self
    }

    /// The same module on behalf of the person whose pass its request carries and the receiving
    /// part has checked itself: `session` comes from that check and from nothing else. `whom`
    /// is the party for which the person acts, with the rights that the receiving part has asked
    /// for. Nothing for another caller, for a role that is no person, and for a confirmation of
    /// somebody else.
    #[must_use]
    pub fn for_person(
        mut self,
        session: Session,
        role: Caller,
        whom: Option<ActingFor>,
    ) -> Option<Self> {
        let Who::Module {
            evidence, person, ..
        } = &mut self.who
        else {
            return None;
        };
        *evidence = match core::mem::replace(evidence, Evidence::Nothing) {
            Evidence::HandedOn(signer, approved) if signer == session.party() => {
                Evidence::Approval(session, approved)
            }
            Evidence::Nothing => Evidence::Session(session),
            _ => return None,
        };
        *person = Some(Behalf {
            role,
            whom,
            channel: None,
            device: None,
        });
        role.is_person().then_some(self)
    }

    /// The same module with the operation that the checked pass of its request names. Nothing
    /// for another caller and for a name that no module has.
    #[must_use]
    pub fn under(mut self, operation: &str) -> Option<Self> {
        let all = crate::Module::ALL.iter().flat_map(|m| m.purposes());
        let known = all.copied().find(|name| *name == operation)?;
        let Who::Module { under, .. } = &mut self.who else {
            return None;
        };
        *under = Some(known);
        Some(self)
    }

    /// The operation of the pass on whose strength a module asks.
    #[must_use]
    pub const fn pass_operation(&self) -> Option<&'static str> {
        match &self.who {
            Who::Module { under, .. } => *under,
            Who::Person { .. } | Who::Staff(_) | Who::Connector(_) | Who::Public => None,
        }
    }

    /// The role of the person on whose behalf a module asks.
    #[must_use]
    pub const fn person_role(&self) -> Option<Caller> {
        match &self.who {
            Who::Module {
                person: Some(behalf),
                ..
            } => Some(behalf.role),
            Who::Person { .. }
            | Who::Module { .. }
            | Who::Staff(_)
            | Who::Connector(_)
            | Who::Public => None,
        }
    }

    /// The same module with the confirmations that it has kept of several persons to one
    /// content. Nothing for who is no module, for none, and for a person or an approval that
    /// stands twice or for two contents. The receiving part decides whom it believes.
    #[must_use]
    pub fn with_kept(mut self, confirmations: Vec<KeptApproval>) -> Option<Self> {
        let Who::Module { kept, .. } = &mut self.who else {
            return None;
        };
        if !distinct_of_one_content(&confirmations) {
            return None;
        }
        *kept = confirmations;
        Some(self)
    }

    /// The confirmations that a calling module has kept and hands on; empty for all others.
    #[must_use]
    pub fn kept(&self) -> &[KeptApproval] {
        match &self.who {
            Who::Module { kept, .. } => kept,
            Who::Person { .. } | Who::Staff(_) | Who::Connector(_) | Who::Public => &[],
        }
    }

    /// Anybody, without a sign-in.
    #[must_use]
    pub const fn public(cell: CellId, channel: Channel) -> Self {
        Self {
            handed: Handed::NOTHING,
            cell,
            channel,
            who: Who::Public,
        }
    }

    /// A connector, by its name.
    #[must_use]
    pub fn connector(cell: CellId, name: &str) -> Self {
        Self {
            handed: Handed::NOTHING,
            cell,
            channel: Channel::System,
            who: Who::Connector(name.to_owned()),
        }
    }

    /// The same person with the device that the platform asserts, also where a module asks on
    /// behalf of the person. Changes nothing for others.
    #[must_use]
    pub fn on_device(mut self, asserted: Device) -> Self {
        match &mut self.who {
            Who::Person { device, .. } => *device = Some(asserted),
            Who::Module {
                person: Some(behalf),
                ..
            } => behalf.device = Some(asserted),
            Who::Staff(_) | Who::Module { .. } | Who::Connector(_) | Who::Public => {}
        }
        self
    }

    /// The same module with the channel in which the person has signed in on whose behalf it
    /// asks, from the checked pass. Changes nothing for others.
    #[must_use]
    pub fn signed_in_at(mut self, channel: Channel) -> Self {
        if let Who::Module {
            person: Some(behalf),
            ..
        } = &mut self.who
        {
            behalf.channel = Some(channel);
        }
        self
    }

    /// Where the person has signed in who asks, or on whose behalf a module asks. Nothing for
    /// whoever is no person.
    #[must_use]
    pub const fn person_channel(&self) -> Option<Channel> {
        match &self.who {
            Who::Person { .. } => Some(self.channel),
            Who::Module {
                person: Some(behalf),
                ..
            } => behalf.channel,
            Who::Staff(_) | Who::Module { .. } | Who::Connector(_) | Who::Public => None,
        }
    }

    /// The same person, acting for somebody else. Changes nothing for others.
    #[must_use]
    pub fn acting(mut self, checked: ActingFor) -> Self {
        if let Who::Person { acting_for, .. } = &mut self.who {
            *acting_for = Some(checked);
        }
        self
    }

    /// The institution and environment.
    #[must_use]
    pub const fn cell(&self) -> CellId {
        self.cell
    }

    /// The kind of caller.
    #[must_use]
    pub const fn caller(&self) -> Caller {
        match &self.who {
            Who::Person { role, .. } => *role,
            Who::Staff(_) => Caller::Staff,
            Who::Module { .. } => Caller::System,
            Who::Connector(_) => Caller::Connector,
            Who::Public => Caller::Public,
        }
    }

    /// The part of the edge that has received the request.
    #[must_use]
    pub const fn channel(&self) -> Channel {
        self.channel
    }

    /// The signed-in party.
    #[must_use]
    pub fn party(&self) -> Option<PartyId> {
        self.evidence().session().map(Session::party)
    }

    /// The person of the staff who asks.
    #[must_use]
    pub fn staff_id(&self) -> Option<StaffId> {
        self.evidence().signed().map(Signed::staff)
    }

    /// For whom the person acts.
    #[must_use]
    pub const fn acting_for(&self) -> Option<&ActingFor> {
        match &self.who {
            Who::Person { acting_for, .. } => acting_for.as_ref(),
            Who::Module {
                person: Some(behalf),
                ..
            } => behalf.whom.as_ref(),
            Who::Staff(_) | Who::Module { .. } | Who::Connector(_) | Who::Public => None,
        }
    }

    /// The thumbprint of the key of the phone.
    #[must_use]
    pub fn phone_key(&self) -> Option<&Hash> {
        self.evidence().session().map(Session::phone_key)
    }

    /// The device of the person who asks, or on whose behalf a module asks.
    #[must_use]
    pub const fn device(&self) -> Option<Device> {
        match &self.who {
            Who::Person { device, .. } => *device,
            Who::Module {
                person: Some(behalf),
                ..
            } => behalf.device,
            Who::Staff(_) | Who::Module { .. } | Who::Connector(_) | Who::Public => None,
        }
    }

    /// What the caller has shown.
    #[must_use]
    pub const fn evidence(&self) -> &Evidence {
        match &self.who {
            Who::Person { evidence, .. } | Who::Module { evidence, .. } | Who::Staff(evidence) => {
                evidence
            }
            Who::Connector(_) | Who::Public => &Evidence::Nothing,
        }
    }

    /// The module that calls.
    #[must_use]
    pub const fn calling_module(&self) -> Option<Module> {
        match &self.who {
            Who::Module { module, .. } => Some(*module),
            Who::Person { .. } | Who::Staff(_) | Who::Connector(_) | Who::Public => None,
        }
    }

    /// The purpose of a module that calls.
    #[must_use]
    pub const fn purpose(&self) -> Option<&'static str> {
        match &self.who {
            Who::Module { purpose, .. } => Some(purpose),
            Who::Person { .. } | Who::Staff(_) | Who::Connector(_) | Who::Public => None,
        }
    }

    /// The ID of the person, or the name of the module or connector that asks; empty before
    /// sign-in.
    #[must_use]
    pub fn name(&self) -> String {
        match &self.who {
            Who::Person { evidence, .. } => {
                let party = evidence.session().map(|s| s.party().to_string());
                // Without a sign-in, a phone key keeps the answers of one phone apart.
                let key = || self.blocking_key().map(|key| key.as_str().to_owned());
                party.or_else(key).unwrap_or_default()
            }
            Who::Staff(_) => self.staff_id().map_or_else(String::new, |s| s.to_string()),
            Who::Module { module, .. } => module.name().to_owned(),
            Who::Connector(name) => name.clone(),
            Who::Public => String::new(),
        }
    }
}

/// What accompanies every request: principal, deadline, the features that are on and, for a
/// change, the key of the intention. Its fields are private, so that it can grow without a
/// change of any caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    principal: Principal,
    deadline: Instant,
    key: Option<UuidText>,
    features: BTreeSet<String>,
    network: Option<Hash>,
    approval: Option<ApprovalId>,
}

impl Call {
    /// A call that only reads, with no feature known to be on.
    #[must_use]
    pub const fn new(principal: Principal, deadline: Instant) -> Self {
        Self {
            principal,
            deadline,
            key: None,
            features: BTreeSet::new(),
            network: None,
            approval: None,
        }
    }

    /// The same call with the key of one intention, as every change needs it.
    #[must_use]
    pub fn with_key(mut self, key: UuidText) -> Self {
        self.key = Some(key);
        self
    }

    /// The same call with the features that the configuration has switched on.
    #[must_use]
    pub fn with_features<'a>(mut self, features: impl IntoIterator<Item = &'a str>) -> Self {
        self.features = features.into_iter().map(str::to_owned).collect();
        self
    }

    /// The same call with the keyed hash of the network address it came from. Only the
    /// request layer says this; no field of a request can.
    #[must_use]
    pub fn with_network(mut self, network: Hash) -> Self {
        self.network = Some(network);
        self
    }

    /// The same call with the approval that the request names. It is no evidence: it counts
    /// only after `identity` has checked it against the content of the acting part.
    #[must_use]
    pub fn with_approval(mut self, approval: ApprovalId) -> Self {
        self.approval = Some(approval);
        self
    }

    /// The approval that the request names.
    #[must_use]
    pub const fn approval(&self) -> Option<ApprovalId> {
        self.approval
    }

    /// The keyed hash of the network address, if the program at the edge gave one.
    #[must_use]
    pub const fn network(&self) -> Option<&Hash> {
        self.network.as_ref()
    }

    /// For whom the call is handled.
    #[must_use]
    pub const fn principal(&self) -> &Principal {
        &self.principal
    }

    /// The moment after which nobody waits for the answer.
    #[must_use]
    pub const fn deadline(&self) -> Instant {
        self.deadline
    }

    /// The idempotency key, if one was given.
    #[must_use]
    pub const fn key(&self) -> Option<&UuidText> {
        self.key.as_ref()
    }

    /// The same call without anything that tells who asks.
    pub(crate) fn anonymous(mut self, keeps_browser_key: bool) -> Self {
        let key = self.principal.browser_key().filter(|_| keeps_browser_key);
        let key = key.cloned();
        self.principal = Principal::public(self.principal.cell, self.principal.channel);
        if let Some(key) = key {
            self.principal = self.principal.signed_by_browser(key);
        }
        self
    }

    /// Whether a feature is on.
    #[must_use]
    pub fn has_feature(&self, name: &str) -> bool {
        self.features.contains(name)
    }
}
