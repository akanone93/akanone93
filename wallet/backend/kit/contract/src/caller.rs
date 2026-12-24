// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The kinds of callers and the ways by which a request arrives.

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
    /// Anybody, without a sign-in. The operation learns nothing of who asks.
    Public,
}

impl Caller {
    /// Every kind, in the order of the documents.
    pub const ALL: [Self; 9] = [
        Self::Customer,
        Self::Agent,
        Self::Merchant,
        Self::Business,
        Self::Partner,
        Self::Staff,
        Self::System,
        Self::Connector,
        Self::Public,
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
            Self::Public => "public",
        }
    }

    /// The kind for a word; nothing for every other word.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|caller| caller.word() == word)
    }

    /// Whether it is a person outside the staff.
    #[must_use]
    pub const fn is_person(self) -> bool {
        !matches!(
            self,
            Self::Staff | Self::System | Self::Connector | Self::Public
        )
    }

    /// Whether it is a person who always acts for a company, a shop or a partner, and so has to
    /// hold the right that opens an operation.
    #[must_use]
    pub const fn acts_for_another(self) -> bool {
        matches!(self, Self::Merchant | Self::Business | Self::Partner)
    }
}

/// The part of the edge that has received a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    /// The app.
    App,
    /// USSD.
    Ussd,
    /// The portal of the staff.
    Ops,
    /// The portal of companies and merchants.
    Business,
    /// Software of a partner.
    Partner,
    /// No person: a job, an event or a connector.
    System,
}
