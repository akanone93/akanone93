// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements about money that leaves: what the engine wants, what the guard permits, what the
//! gate has sent.

use alloc::string::String;

use super::{Common, Kind, Single};
use crate::members::{Field, INSIDE, Members as _};
use crate::words::{
    Amount, ApprovalId, Currency, Hash, InstructionId, LedgerAccountId, MovementId, Owner,
    PermitId, Text, Word,
};
use crate::{Instant, Object, Refusal, Value};

codes! {
    /// The way by which money leaves.
    pub enum Exit {
        /// An account at a bank.
        Bank = "bank",
        /// A payment network.
        Network = "network",
        /// Another country.
        Abroad = "abroad",
        /// A biller.
        Biller = "biller",
        /// A partner.
        Partner = "partner",
        /// A card.
        Card = "card",
        /// Cash at an agent.
        Cash = "cash",
        /// Settlement between institutions.
        Settlement = "settlement",
        /// A wallet, in connected mode.
        Wallet = "wallet",
    }
}

codes! {
    /// Whose word makes a movement genuine.
    pub enum ProofClass {
        /// The paying person.
        Person = "person",
        /// The users or the software of a company.
        Company = "company",
        /// A consent for repeated payments.
        Mandate = "mandate",
        /// The approval that made a payer code.
        Code = "code",
        /// The statement about incoming money.
        Inbound = "inbound",
        /// The statement of a network about a debit without a mandate of the customer.
        Debit = "debit",
        /// The statement about a card payment.
        Card = "card",
        /// The original payment.
        Origin = "origin",
        /// A signed rule.
        Rule = "rule",
        /// Two of the staff.
        Staff = "staff",
    }
}

/// What an instruction belongs to. An ID of another entity is refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ordered {
    /// A movement.
    Movement(MovementId),
    /// The approval of an online card payment, which is no movement.
    OnlineApproval(ApprovalId),
}

impl Word for Ordered {
    fn guess(text: &str) -> Option<Self> {
        MovementId::guess(text)
            .map(Self::Movement)
            .or_else(|| ApprovalId::guess(text).map(Self::OnlineApproval))
    }

    fn write(&self) -> String {
        match self {
            Self::Movement(id) => id.write(),
            Self::OnlineApproval(id) => id.write(),
        }
    }
}

members! {
    /// `wallet-instruction`: what the engine wants a connector to do, one effect outside.
    pub struct Instruction {
        /// The movement, or the approval of an online card payment.
        "movement" movement: Ordered,
        /// Type of the movement; `online_approval` for an approval and only there.
        "act" act: Text,
        /// The way by which the money leaves.
        "exit" exit: Exit,
        /// The registered connector; none for cash.
        "connector" connector: Option<Text>,
        /// The operation of the connector; none for cash.
        "op" op: Option<Text>,
        /// The key of the call, equal on every repeat.
        "request_key" request_key: Text,
        /// Amount.
        "amount" amount: Amount,
        /// Currency.
        "currency" currency: Currency,
        /// The ledger account that pays.
        "from" from: LedgerAccountId,
        /// Destination in its machine form.
        "to" to: Text,
        /// Who pays.
        "payer" payer: Owner,
        /// Whose word makes the movement genuine.
        "class" class: ProofClass,
        /// From when on it must not be executed.
        "not_after" not_after: Instant,
    }
}

impl Kind for Instruction {
    const TYP: &'static str = "wallet-instruction";

    /// Connector and operation are missing for cash and only there. The statement ends with
    /// `not_after`, so whoever checks its times also keeps this limit.
    fn fits(&self, common: &Common) -> bool {
        let named = self.exit != Exit::Cash;
        let approval = matches!(self.movement, Ordered::OnlineApproval(_));
        common.is_named_by::<InstructionId>()
            && approval == (self.act.as_str() == "online_approval")
            && self.connector.is_some() == named
            && self.op.is_some() == named
            && self.not_after == common.exp
    }
}

members! {
    /// `wallet-permit`: the permission of the guard for exactly one instruction.
    pub struct Permit {
        /// Hash of the complete statement of the instruction.
        "instruction" instruction: Hash,
        /// Copied from the instruction.
        "request_key" request_key: Text,
        /// Copied from the instruction; none for cash.
        "connector" connector: Option<Text>,
        /// Copied from the instruction; none for cash.
        "op" op: Option<Text>,
        /// Copied from the instruction.
        "amount" amount: Amount,
        /// Copied from the instruction.
        "currency" currency: Currency,
        /// Hash of the destination.
        "to_hash" to_hash: Hash,
    }
}

impl Kind for Permit {
    const TYP: &'static str = "wallet-permit";

    fn fits(&self, common: &Common) -> bool {
        common.is_named_by::<PermitId>() && self.connector.is_some() == self.op.is_some()
    }
}

members! {
    /// What came in after a request.
    pub struct GateAnswer {
        /// Hash of the message that came in.
        "answer_hash" answer_hash: Hash,
        /// Value of the registered status field.
        "status" status: Text,
        /// When the answer came in.
        "answered_at" answered_at: Instant,
    }
}

/// What followed a request, written as `result` with the members of an answer beside it.
#[derive(Clone, PartialEq, Eq)]
pub enum GateResult {
    /// `answered`.
    Answered(GateAnswer),
    /// `no_answer`: the outcome stays unknown. It says nothing about whether money has left.
    NoAnswer,
}

impl Field for GateResult {
    fn put(&self, name: &str, into: &mut Object) -> Result<(), Refusal> {
        let result = match self {
            Self::Answered(answer) => {
                answer.put(into, INSIDE)?;
                "answered"
            }
            Self::NoAnswer => "no_answer",
        };
        into.put(name, Value::Text(result.into()))
    }

    fn take(name: &str, from: &mut Object) -> Result<Self, Refusal> {
        match from.take(name) {
            Some(Value::Text(result)) if result == "answered" => {
                GateAnswer::take(from, INSIDE).map(Self::Answered)
            }
            Some(Value::Text(result)) if result == "no_answer" => Ok(Self::NoAnswer),
            _ => Err(Refusal::Content),
        }
    }
}

members! {
    /// `wallet-gate`: what really went out and came in, signed by the gate.
    pub struct Gate {
        /// What followed. The members of an answer stand there only with one.
        "result" result: GateResult,
        /// Hash of the complete statement of the instruction.
        "instruction" instruction: Hash,
        /// Hash of the complete statement of the permit.
        "permit" permit: Hash,
        /// Hash of the message that went out.
        "request_hash" request_hash: Hash,
        /// When the message went out.
        "sent_at" sent_at: Instant,
    }
}

impl Kind for Gate {
    const TYP: &'static str = "wallet-gate";
}

impl Single for Instruction {}
impl Single for Permit {}
impl Single for Gate {}
