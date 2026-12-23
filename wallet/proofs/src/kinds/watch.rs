// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements of the watch and of the parts that keep a chain.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::exit::Exit;
use super::{Common, Kind};
use crate::Instant;
use crate::words::{Hash, LedgerAccountId, Owner, PartyId, StopId, Text, Word};

members! {
    /// `wallet-cover`: how much money of each account is proven.
    pub struct Cover {
        /// Number of the batch, without gaps.
        "n" n: u64,
        /// Number of the last permit contained in the amounts.
        "permits" permits: u64,
        /// The accounts.
        "accounts" accounts: Vec<Covered>,
    }
}

impl Kind for Cover {
    const TYP: &'static str = "wallet-cover";
    const MAX_BYTES: usize = 1024 * 1024;
}

/// One account of a cover, written as `<ledger account>/<owner>/<available>/<last line>`.
#[derive(Clone, PartialEq, Eq)]
pub struct Covered {
    /// The ledger account.
    pub account: LedgerAccountId,
    /// Whose money it is.
    pub owner: Owner,
    /// Proven available amount in the smallest unit.
    pub available: u64,
    /// Sequence of the last line counted.
    pub last_line: u64,
}

impl Word for Covered {
    fn guess(text: &str) -> Option<Self> {
        let mut parts = text.split('/');
        let covered = Self {
            account: Word::guess(parts.next()?)?,
            owner: Word::guess(parts.next()?)?,
            available: Word::guess(parts.next()?)?,
            last_line: Word::guess(parts.next()?)?,
        };
        parts.next().is_none().then_some(covered)
    }

    fn write(&self) -> String {
        let (account, owner) = (self.account.write(), self.owner.write());
        format!("{account}/{owner}/{}/{}", self.available, self.last_line)
    }
}

codes! {
    /// What a stop order does.
    pub enum StopAction {
        /// Stops the scope.
        Stop = "stop",
        /// Makes the rules of the scope tighter.
        Tighten = "tighten",
        /// Ends a stop.
        Lift = "lift",
    }
}

codes! {
    /// The service level of a cell, from open to closed.
    pub enum ServiceLevel {
        /// Everything works.
        Normal = "normal",
        /// Lower limits.
        Tightened = "tightened",
        /// Only what was used before.
        Safe = "safe",
        /// Only reading.
        ReadOnly = "read_only",
        /// Nothing.
        Closed = "closed",
    }
}

/// What a stop order acts on, written as `cell` or as a word, a colon and a name.
#[derive(Clone, PartialEq, Eq)]
pub enum Scope {
    /// The whole cell.
    Cell,
    /// One way by which money leaves.
    Exit(Exit),
    /// One connector.
    Connector(Text),
    /// One part.
    Part(Text),
    /// One module.
    Module(Text),
    /// One party.
    Party(PartyId),
    /// One account.
    Account(Text),
    /// One key, by its `kid`.
    Key(Text),
    /// One release, by its digest.
    Release(Text),
}

impl Word for Scope {
    fn guess(text: &str) -> Option<Self> {
        if text == "cell" {
            return Some(Self::Cell);
        }
        let (word, name) = text.split_once(':')?;
        match word {
            "exit" => Exit::guess(name).map(Self::Exit),
            "connector" => Text::guess(name).map(Self::Connector),
            "part" => Text::guess(name).map(Self::Part),
            "module" => Text::guess(name).map(Self::Module),
            "party" => PartyId::guess(name).map(Self::Party),
            "account" => Text::guess(name).map(Self::Account),
            "key" => Text::guess(name).map(Self::Key),
            "release" => Text::guess(name).map(Self::Release),
            _ => None,
        }
    }

    fn write(&self) -> String {
        match self {
            Self::Cell => "cell".into(),
            Self::Exit(exit) => format!("exit:{}", exit.write()),
            Self::Connector(name) => format!("connector:{}", name.as_str()),
            Self::Part(name) => format!("part:{}", name.as_str()),
            Self::Module(name) => format!("module:{}", name.as_str()),
            Self::Party(id) => format!("party:{}", id.write()),
            Self::Account(name) => format!("account:{}", name.as_str()),
            Self::Key(name) => format!("key:{}", name.as_str()),
            Self::Release(name) => format!("release:{}", name.as_str()),
        }
    }
}

members! {
    /// `wallet-stop`: an order of the watch. A `lift` also needs signatures that the receiver
    /// checks itself.
    pub struct Stop {
        /// Number of the order, rising without gaps for each cell.
        "n" n: u64,
        /// What the order does.
        "action" action: StopAction,
        /// What it acts on.
        "scope" scope: Scope,
        /// The service level; only with the scope `cell`, and always there.
        "level" level: Option<ServiceLevel>,
        /// Code of the reason.
        "reason" reason: Text,
        /// When the stop ends by itself, if the order says so.
        "until" until: Option<Instant>,
    }
}

impl Kind for Stop {
    const TYP: &'static str = "wallet-stop";

    fn fits(&self, common: &Common) -> bool {
        common.is_named_by::<StopId>() && self.level.is_some() == (self.scope == Scope::Cell)
    }
}

members! {
    /// `wallet-root`: the head of a chain at one moment. A root is never replaced.
    pub struct Root {
        /// The chain.
        "chain" chain: Text,
        /// Number of the root.
        "n" n: u64,
        /// Number of entries.
        "count" count: u64,
        /// Hash of the last entry.
        "head" head: Hash,
        /// Hash of the root before.
        "prev" prev: Hash,
    }
}

impl Kind for Root {
    const TYP: &'static str = "wallet-root";
}

members! {
    /// `wallet-witness`: the second place has seen this root. It repeats the members of the root.
    pub struct Witness {
        /// The chain.
        "chain" chain: Text,
        /// Number of the root.
        "n" n: u64,
        /// Number of entries.
        "count" count: u64,
        /// Hash of the last entry.
        "head" head: Hash,
        /// Hash of the root before.
        "prev" prev: Hash,
    }
}

impl Kind for Witness {
    const TYP: &'static str = "wallet-witness";
}
