// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The declaration of an operation, and what is refused because of it.

use kit_errors::codes::general::General;
use kit_errors::{Failure, Value};

use crate::{Call, Caller};

/// What a caller has to show, in the words of the documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approval {
    /// Nothing.
    None,
    /// A signed-in person.
    Session,
    /// An approval of exactly this content.
    Approve,
    /// An approval with a second factor or a second person.
    ApprovePlus,
    /// The named permission.
    Permission,
    /// The signatures of two persons.
    FourEyes,
    /// A written reason.
    Reason,
}

/// How far the device of the caller must be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Assurance {
    /// `AL0`.
    Al0,
    /// `AL1`.
    Al1,
    /// `AL2`.
    Al2,
    /// `AL3`.
    Al3,
}

/// One kind of caller of an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// The kind of caller.
    pub caller: Caller,
    /// The only modules that may call; empty for no such limit.
    pub only: &'static [&'static str],
    /// What this caller has to show.
    pub needs: &'static [Approval],
}

/// The declaration of one operation, written by `contract-gen` from document and `.proto` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    /// The name without the package.
    pub name: &'static str,
    /// The name with the package.
    pub full_name: &'static str,
    /// Who may call it.
    pub access: &'static [Access],
    /// The permission of staff; empty for none.
    pub permission: &'static str,
    /// The right to act for somebody else; empty for none.
    pub right: &'static str,
    /// The feature that must be on; empty for none.
    pub feature: &'static str,
    /// The lowest level of the device.
    pub assurance: Assurance,
    /// The steps of a change; empty for an operation that only reads.
    pub steps: &'static [&'static str],
}

impl Operation {
    /// Whether the operation changes something and therefore needs a key.
    #[must_use]
    pub const fn changes(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Finds an operation by its name without the package.
    ///
    /// # Errors
    /// `WLT-0004` for a name that the table does not hold.
    pub fn find(table: &'static [Self], name: &str) -> Result<&'static Self, Failure> {
        let found = table.iter().find(|operation| operation.name == name);
        found.ok_or_else(Self::unknown)
    }

    /// The refusal of a name that no table holds, `WLT-0004`.
    #[must_use]
    pub fn unknown() -> Failure {
        Failure::new(General::NOT_FOUND)
    }

    /// Refuses a call that this operation never takes.
    ///
    /// # Errors
    /// `WLT-0005` for a caller that the table does not name, `WLT-0002` for a change without a
    /// key.
    pub fn admit(&self, call: &Call) -> Result<(), Failure> {
        let principal = call.principal();
        let named = self.access.iter().any(|access| {
            access.caller == principal.caller()
                && (access.only.is_empty() || access.only.contains(&principal.name()))
        });
        if !named {
            return Err(Failure::new(General::NOT_ALLOWED));
        }
        if self.changes() && call.key().is_none() {
            return Err(Failure::new(General::INVALID_REQUEST)
                .with_value("field", Value::Term("idempotency_key")));
        }
        Ok(())
    }
}
