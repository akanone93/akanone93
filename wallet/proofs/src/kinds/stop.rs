// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-stop`: what the watch orders every part to stop, and what it wants to lift.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::exit::Exit;
use super::{Common, Kind, Single};
use crate::evidence::sent::SentEvidence;
use crate::members::Field;
use crate::words::{LedgerAccountId, PartyId, StopId, Text, Word};
use crate::{Instant, Object, Refusal, Value};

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

impl ServiceLevel {
    const fn rank(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Tightened => 1,
            Self::Safe => 2,
            Self::ReadOnly => 3,
            Self::Closed => 4,
        }
    }

    /// Whether this level lets more happen than the other.
    #[must_use]
    pub const fn is_wider_than(self, other: Self) -> bool {
        self.rank() < other.rank()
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
    /// One ledger account.
    Account(LedgerAccountId),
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
            "account" => LedgerAccountId::guess(name).map(Self::Account),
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
            Self::Account(id) => format!("account:{}", id.write()),
            Self::Key(name) => format!("key:{}", name.as_str()),
            Self::Release(name) => format!("release:{}", name.as_str()),
        }
    }
}

codes! {
    /// What an order does that acts by itself.
    pub enum Restriction {
        /// Stops the scope.
        Stop = "stop",
        /// Makes the rules of the scope tighter.
        Tighten = "tighten",
    }
}

/// What a stop order does, written as `action`, `scope`, `level` and `evidence`.
///
/// The two cases have two types, so that a function that carries out a restriction cannot be given
/// a lift.
#[derive(Clone, PartialEq, Eq)]
pub enum StopAction {
    /// `stop` or `tighten`.
    Restrict(Restrict),
    /// `lift`.
    Lift(UnprovenLift),
}

/// An order that acts as soon as it is read.
#[derive(Clone, PartialEq, Eq)]
pub struct Restrict {
    /// What it does.
    pub restriction: Restriction,
    /// What it acts on.
    pub scope: Scope,
    /// The service level; only with the scope `cell`, and always there. A receiver that is at a
    /// tighter level already compares with [`ServiceLevel::is_wider_than`]: a step to a wider
    /// level is a lift, whatever the order calls itself, and needs two staff signatures.
    pub level: Option<ServiceLevel>,
}

/// An order that wants to end a stop. The signature of the watch is checked, but the order must
/// not act yet: the receiver must first check the proof that `needs` names, itself.
#[derive(Clone, PartialEq, Eq)]
pub struct UnprovenLift {
    /// What it acts on.
    pub scope: Scope,
    /// The service level; only with the scope `cell`, and always there.
    pub level: Option<ServiceLevel>,
    /// The proof without which nothing is lifted.
    pub needs: LiftProof,
}

/// Whose word is needed beside that of the watch before a stop is lifted.
#[derive(Clone, PartialEq, Eq)]
pub enum LiftProof {
    /// Two staff signatures of the kind `stop_lift`. They come beside the order.
    TwoStaff,
    /// The evidence of the person who has asked for the stop: at least two proofs, no two of them
    /// by the same key and method. Nothing in them is checked yet. The keys must have been active
    /// before the stop.
    Person(Vec<SentEvidence>),
}

const ACTION: &str = "action";
const LIFT: &str = "lift";
const EVIDENCE: &str = "evidence";

impl Field for StopAction {
    fn put(&self, _: &str, into: &mut Object) -> Result<(), Refusal> {
        let (scope, level) = match self {
            Self::Restrict(order) => {
                order.restriction.put(ACTION, into)?;
                (&order.scope, &order.level)
            }
            Self::Lift(order) => {
                into.put(ACTION, Value::Text(LIFT.into()))?;
                if let LiftProof::Person(proofs) = &order.needs {
                    let texts = proofs.iter().map(SentEvidence::to_text);
                    into.put(EVIDENCE, Value::List(texts.collect::<Result<_, _>>()?))?;
                }
                (&order.scope, &order.level)
            }
        };
        scope.put("scope", into)?;
        level.put("level", into)
    }

    fn take(_: &str, from: &mut Object) -> Result<Self, Refusal> {
        let (Some(Value::Text(action)), Some(Value::Text(scope))) =
            (from.take(ACTION), from.take("scope"))
        else {
            return Err(Refusal::Content);
        };
        let scope = Scope::read(&scope).map_err(|_| Refusal::Scope)?;
        let level = Field::take("level", from)?;
        if action == LIFT {
            let needs = match from.take(EVIDENCE) {
                None => LiftProof::TwoStaff,
                Some(Value::List(texts)) => {
                    let proofs = texts.iter().map(|text| SentEvidence::from_text(text));
                    LiftProof::Person(proofs.collect::<Result<_, _>>()?)
                }
                Some(Value::Text(_)) => return Err(Refusal::Content),
            };
            return Ok(Self::Lift(UnprovenLift {
                scope,
                level,
                needs,
            }));
        }
        Ok(Self::Restrict(Restrict {
            restriction: Restriction::read(&action)?,
            scope,
            level,
        }))
    }
}

impl UnprovenLift {
    /// Only a stop that a person has asked for is lifted by this person.
    fn fits(&self, reason: &Text) -> bool {
        let LiftProof::Person(proofs) = &self.needs else {
            return true;
        };
        let different = proofs.iter().enumerate().all(|(place, proof)| {
            let mut before = proofs.iter().take(place);
            before.all(|other| (other.method, other.key) != (proof.method, proof.key))
        });
        reason.as_str() == "own_stop"
            && matches!(self.scope, Scope::Party(_))
            && proofs.len() >= 2
            && different
    }
}

members! {
    /// `wallet-stop`: an order of the watch.
    pub struct Stop {
        /// Number of the order, rising without gaps for each cell.
        "n" n: u64,
        /// What the order does, and on what.
        "action" action: StopAction,
        /// Code of the reason.
        "reason" reason: Text,
        /// When the stop ends by itself, if the order says so.
        "until" until: Option<Instant>,
    }
}

impl Kind for Stop {
    const TYP: &'static str = "wallet-stop";

    fn fits(&self, common: &Common) -> bool {
        let (scope, level, proven) = match &self.action {
            StopAction::Restrict(order) => (&order.scope, order.level, true),
            StopAction::Lift(order) => (&order.scope, order.level, order.fits(&self.reason)),
        };
        common.is_named_by::<StopId>() && proven && level.is_some() == (*scope == Scope::Cell)
    }
}

impl Single for Stop {}
