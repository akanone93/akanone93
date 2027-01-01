// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The declaration of an operation.

use kit_errors::GeneralError;

use crate::{Caller, Module, acts};

/// What a caller has to show, in the words of the documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

impl Approval {
    /// Every word with its value.
    const WORDS: [(&'static str, Self); 7] = [
        ("none", Self::None),
        ("session", Self::Session),
        ("approve", Self::Approve),
        ("approve+", Self::ApprovePlus),
        ("permission", Self::Permission),
        ("four-eyes", Self::FourEyes),
        ("reason", Self::Reason),
    ];

    /// The value of one word of the documents; nothing for every other word.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        let known = Self::WORDS.iter().find(|(known, _)| *known == word);
        known.map(|(_, value)| *value)
    }

    /// The values of one approval as the documents write it, such as `four-eyes+reason`;
    /// nothing for an unknown word.
    #[must_use]
    pub fn set(text: &str) -> Option<Vec<Self>> {
        match Self::named(text) {
            Some(one) => Some(vec![one]),
            None => text.split('+').map(Self::named).collect(),
        }
    }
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

/// What an operation does. It fixes what its function takes and can answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Changes nothing.
    Reads,
    /// All changes stand in one transaction of the own database.
    Writes,
    /// Has steps outside the own database, or several transactions; its result can be unknown.
    Acts,
}

/// An approval that the module demands itself, because it depends on the content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heavier {
    /// What the caller then has to show.
    pub needs: &'static [Approval],
    /// When, in the words of the document.
    pub when: &'static str,
}

/// One kind of caller of an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// The kind of caller.
    pub caller: Caller,
    /// The modules that may call; empty for every other kind of caller.
    pub modules: &'static [Module],
    /// The only connectors that may call; empty for no such limit.
    pub connectors: &'static [&'static str],
    /// What this caller always has to show, before the module sees the call.
    pub needs: &'static [Approval],
    /// What the module demands beyond it with [`Admitted::demand`](crate::Admitted::demand).
    pub heavier: &'static [Heavier],
    /// Permissions or rights that open nothing and only widen the answer; see
    /// [`Admitted::widened`](crate::Admitted::widened).
    pub widening: &'static [&'static str],
    /// The operations whose pass this caller may bring; empty for no such words in the
    /// document. With them, a pass of any other operation is refused (`ARC-087`).
    pub passes: &'static [&'static str],
}

impl Access {
    /// A caller that has to show this and nothing heavier.
    #[must_use]
    pub const fn new(caller: Caller, needs: &'static [Approval]) -> Self {
        Self {
            caller,
            modules: &[],
            connectors: &[],
            needs,
            heavier: &[],
            widening: &[],
            passes: &[],
        }
    }

    /// The modules that may call without a person.
    #[must_use]
    pub const fn modules(modules: &'static [Module], needs: &'static [Approval]) -> Self {
        Self {
            modules,
            ..Self::new(Caller::System, needs)
        }
    }

    /// The same with the approvals that the module demands itself.
    #[must_use]
    pub const fn heavier(self, heavier: &'static [Heavier]) -> Self {
        Self { heavier, ..self }
    }

    /// The same with permissions or rights that only widen the answer.
    #[must_use]
    pub const fn widening(self, widening: &'static [&'static str]) -> Self {
        Self { widening, ..self }
    }

    /// The same with the only operations whose pass is taken.
    #[must_use]
    pub const fn passes(self, passes: &'static [&'static str]) -> Self {
        Self { passes, ..self }
    }

    /// The same for these connectors only.
    #[must_use]
    pub const fn connectors(self, connectors: &'static [&'static str]) -> Self {
        Self { connectors, ..self }
    }
}

/// The declaration of one operation, written by `contract-gen` from document and `.proto` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    /// The name without the package.
    pub name: &'static str,
    /// The name with the package.
    pub full_name: &'static str,
    /// What it does.
    pub effect: Effect,
    /// Who may call it.
    pub access: &'static [Access],
    /// The permissions of staff and the rights of persons who act for a company, a shop or a
    /// partner that open it; one of them is enough. Empty if none is needed.
    pub permissions: &'static [&'static str],
    /// The feature that must be on; empty for none.
    pub feature: &'static str,
    /// The lowest level of the device of a person.
    pub assurance: Assurance,
    /// The steps of a change; empty for an operation that only reads.
    pub steps: &'static [&'static str],
    /// What a person confirms, each act that is accepted; empty where no person approves.
    pub acts: &'static [&'static str],
    /// The field of the request with the confirmation that a module hands on; empty for none.
    pub confirmation: &'static str,
    /// The field of the request with a part of a file; empty for none.
    pub part: &'static str,
    /// Whether the request names an entity by its ID, which can be that of somebody else.
    pub takes_id: bool,
}

impl Operation {
    /// Whether the operation changes something and therefore needs a key.
    #[must_use]
    pub const fn changes(&self) -> bool {
        !matches!(self.effect, Effect::Reads)
    }

    /// The operations whose pass it takes, if its document names any.
    pub fn named_passes(&self) -> impl Iterator<Item = &'static str> {
        self.access.iter().flat_map(|a| a.passes.iter().copied())
    }

    /// Its name in the tables of causes and requests. They begin every name with a small letter,
    /// so the changes of the interfaces that modules share have a name of their own there.
    #[must_use]
    pub fn stored_name(&self) -> &'static str {
        match self.full_name {
            "ClosureParticipant.Close" => "closure.Close",
            "StaffQueue.Put" => "queue.Put",
            "StaffQueue.Withdraw" => "queue.Withdraw",
            name => name,
        }
    }

    /// The permissions of staff that open it. Their names begin with `wallet.`; those of rights
    /// never do.
    pub fn of_staff(&self) -> impl Iterator<Item = &'static str> {
        let all = self.permissions.iter().copied();
        all.filter(|name| name.starts_with("wallet."))
    }

    /// The rights that open it for a person who acts for somebody else.
    pub fn of_others(&self) -> impl Iterator<Item = &'static str> {
        let all = self.permissions.iter().copied();
        all.filter(|name| !name.starts_with("wallet."))
    }

    /// Whether a person may confirm this act for the operation. `payment` stands for every act
    /// of a payment.
    #[must_use]
    pub fn accepts(&self, act: &str) -> bool {
        self.acts
            .iter()
            .any(|own| *own == act || *own == acts::PAYMENT && acts::PAYMENTS.contains(&act))
    }

    /// Finds an operation by its name without the package.
    ///
    /// # Errors
    /// `WLT-0004` for a name that the table does not hold.
    pub fn find(table: &'static [Self], name: &str) -> Result<&'static Self, GeneralError> {
        let found = table.iter().find(|operation| operation.name == name);
        found.ok_or(GeneralError::NotFound)
    }
}
