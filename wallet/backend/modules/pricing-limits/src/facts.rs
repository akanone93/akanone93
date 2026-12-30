// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is known about a movement when rules are applied.

use std::collections::BTreeMap;

use crate::Code;

/// The facts with a name as value. A fact that has no meaning for a movement, for example the
/// route of a transfer inside, gets a name of its own such as `none`; a missing one is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CodeField {
    /// Type of the movement.
    MovementType,
    /// Way in: app, USSD, outlet, interface.
    Channel,
    /// Role of the party in the movement.
    Role,
    /// Level of the customer.
    Level,
    /// Segment of the customer.
    Segment,
    /// Network or partner that carries the movement.
    Route,
    /// Kind of payee.
    PayeeKind,
    /// Class of the agent.
    AgentClass,
    /// Region of the agent.
    Region,
    /// Level of integrity of the device.
    Assurance,
}

impl CodeField {
    /// The name of the field in documents.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MovementType => "movement_type",
            Self::Channel => "channel",
            Self::Role => "role",
            Self::Level => "level",
            Self::Segment => "segment",
            Self::Route => "route",
            Self::PayeeKind => "payee_kind",
            Self::AgentClass => "agent_class",
            Self::Region => "region",
            Self::Assurance => "assurance",
        }
    }
}

/// The facts with a number as value, never below zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NumberField {
    /// Amount of the movement in smallest units.
    Amount,
    /// Full hours since the relation began.
    RelationAgeHours,
    /// Full hours since the device was registered.
    DeviceAgeHours,
    /// Full hours since the last security event; [`NEVER`] if there was none.
    SecurityEventHours,
}

/// The number of hours since something that never happened.
pub const NEVER: i64 = i64::MAX;

/// What is known about one side of a movement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    codes: BTreeMap<CodeField, Code>,
    numbers: BTreeMap<NumberField, i64>,
}

impl Facts {
    /// The same facts with this one set.
    #[must_use]
    pub fn with(mut self, field: CodeField, value: Code) -> Self {
        self.codes.insert(field, value);
        self
    }

    /// The same facts with this number set.
    #[must_use]
    pub fn with_number(mut self, field: NumberField, value: i64) -> Self {
        self.numbers.insert(field, value);
        self
    }

    /// The value of a fact, or nothing if it is not known.
    #[must_use]
    pub fn code(&self, field: CodeField) -> Option<&Code> {
        self.codes.get(&field)
    }

    /// The value of a number, or nothing if it is not known.
    #[must_use]
    pub fn number(&self, field: NumberField) -> Option<i64> {
        self.numbers.get(&field).copied()
    }

    /// Every known fact with a name as value.
    pub fn codes(&self) -> impl Iterator<Item = (CodeField, &Code)> {
        self.codes.iter().map(|(field, value)| (*field, value))
    }
}
