// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who calls, until when, and for which intention.

use kit_ids::{Instant, PartyId, StaffId};

use crate::UuidText;

/// The kinds of callers that a table of operations names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Caller {
    /// A customer.
    Customer,
    /// An agent or an assistant.
    Agent,
    /// A merchant or a cashier.
    Merchant,
    /// A person of a company.
    Business,
    /// A partner.
    Partner,
    /// A person of the staff.
    Staff,
    /// A module, for a job or an event.
    System,
    /// A program that is connected to an external system.
    Connector,
}

impl Caller {
    /// Every kind, in the order of the documents.
    pub const ALL: [Self; 8] = [
        Self::Customer,
        Self::Agent,
        Self::Merchant,
        Self::Business,
        Self::Partner,
        Self::Staff,
        Self::System,
        Self::Connector,
    ];

    /// The word of the documents.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Agent => "agent",
            Self::Merchant => "merchant",
            Self::Business => "business",
            Self::Partner => "partner",
            Self::Staff => "staff",
            Self::System => "system",
            Self::Connector => "connector",
        }
    }

    /// The kind for a word; nothing for every other word.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|caller| caller.word() == word)
    }
}

/// For whom a call is handled. Whoever builds it has checked the evidence itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Principal {
    caller: Caller,
    name: String,
    party: Option<PartyId>,
    staff: Option<StaffId>,
}

impl Principal {
    /// A person outside the staff. Nothing for a kind that is no such person.
    #[must_use]
    pub fn person(caller: Caller, party: PartyId) -> Option<Self> {
        let person = !matches!(caller, Caller::Staff | Caller::System | Caller::Connector);
        person.then(|| Self {
            caller,
            name: party.to_string(),
            party: Some(party),
            staff: None,
        })
    }

    /// A person of the staff.
    #[must_use]
    pub fn staff(staff: StaffId) -> Self {
        Self {
            caller: Caller::Staff,
            name: staff.to_string(),
            party: None,
            staff: Some(staff),
        }
    }

    /// A module of the cell, by its name in the module map.
    #[must_use]
    pub fn module(name: &'static str) -> Self {
        Self::program(Caller::System, name)
    }

    /// A connector, by its name.
    #[must_use]
    pub fn connector(name: &'static str) -> Self {
        Self::program(Caller::Connector, name)
    }

    fn program(caller: Caller, name: &'static str) -> Self {
        Self {
            caller,
            name: name.to_owned(),
            party: None,
            staff: None,
        }
    }

    /// The kind of caller.
    #[must_use]
    pub const fn caller(&self) -> Caller {
        self.caller
    }

    /// The ID of the person, or the name of the module or connector.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The party, for a person outside the staff.
    #[must_use]
    pub const fn party(&self) -> Option<PartyId> {
        self.party
    }

    /// The person of the staff.
    #[must_use]
    pub const fn staff_id(&self) -> Option<StaffId> {
        self.staff
    }
}

/// What accompanies every request: principal, deadline and, for a change, the key of the
/// intention. Its fields are private, so that it can grow without a change of any caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    principal: Principal,
    deadline: Instant,
    key: Option<UuidText>,
}

impl Call {
    /// A call that only reads.
    #[must_use]
    pub const fn new(principal: Principal, deadline: Instant) -> Self {
        Self {
            principal,
            deadline,
            key: None,
        }
    }

    /// The same call with the key of one intention, as every change needs it.
    #[must_use]
    pub fn with_key(mut self, key: UuidText) -> Self {
        self.key = Some(key);
        self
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
}
