// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one way to a decision: all facts in, a permit or a refusal out.

use proofs::{Hash, Instant, InstructionId, Text};

use super::order::{self, Order};
use super::settle::{Books, Case, Grant, Refused, settle};
use super::{Backed, Use, examine, facts::Registers};
use crate::home::{Desk, Home, UsedStatement};
use crate::refusal::GuardError;
use crate::request::PermitRequest;

/// Everything that one decision needs. Nothing else is read.
#[derive(Clone, Copy)]
pub struct Facts<'a> {
    /// What the instance was given when it was installed.
    pub home: &'a Home,
    /// The present time.
    pub now: Instant,
    /// What the caller hands over. Nothing in it is believed.
    pub request: &'a PermitRequest,
    /// What the registers say.
    pub registers: &'a Registers,
    /// What was counted and stored. It must be read while no other instance can change it.
    pub books: &'a Books,
}

/// What may be signed, and what must be written in the same transaction.
pub struct Permit {
    /// Hash of the instruction.
    pub instruction: Hash,
    /// Its ID.
    pub instruction_id: InstructionId,
    /// The operation of the connector that it names.
    pub op: Option<Text>,
    /// Its request key: a repeat gets the stored answer.
    pub request_key: Text,
    /// Amounts and counters.
    pub grant: Grant,
    /// The consents that are used up.
    pub uses: Vec<Use>,
    /// What leaves, to be counted as used of each consent.
    pub amount_used: u64,
    /// The statements that must not be used again.
    pub statements: Vec<UsedStatement>,
}

/// Permit or refusal.
pub enum Decision {
    /// Money may leave.
    Permit(Box<Permit>),
    /// Nothing may leave.
    Refused(Refused),
}

/// Decides steps 1 to 8 of `modules/guard.md` §4.1. A policy that does not act yet decides
/// nothing.
#[must_use]
pub fn decide(facts: &Facts<'_>) -> Decision {
    match all_steps(facts) {
        Ok(permit) => Decision::Permit(Box::new(permit)),
        Err(refused) => Decision::Refused(refused),
    }
}

fn all_steps(facts: &Facts<'_>) -> Result<Permit, Refused> {
    let prepared = prepare(facts.home, facts.now, facts.request, facts.registers)?;
    prepared.settle(facts.home, facts.registers, facts.books, facts.now)
}

/// The result of steps 1 to 5, which need no books.
pub(crate) struct Prepared {
    pub(crate) order: Order,
    pub(crate) backed: Backed,
    pub(crate) statements: Vec<UsedStatement>,
}

/// Steps 1 to 5 of the decision.
pub(crate) fn prepare(
    home: &Home,
    now: Instant,
    request: &PermitRequest,
    registers: &Registers,
) -> Result<Prepared, GuardError> {
    let acts = registers.policy.effective_at.is_some_and(|at| at <= now);
    let mut desk = Desk::new(home, now);
    let order = order::open(&mut desk, &request.instruction)?;
    if !acts {
        return Err(GuardError::GuardUnavailable);
    }
    let backed = examine(&mut desk, &order, request, registers)?;
    Ok(Prepared {
        order,
        backed,
        statements: desk.used,
    })
}

impl Prepared {
    /// Steps 6 to 8, with books that no other instance can change meanwhile.
    pub(crate) fn settle(
        self,
        home: &Home,
        registers: &Registers,
        books: &Books,
        now: Instant,
    ) -> Result<Permit, Refused> {
        let case = Case {
            home,
            order: &self.order,
            backed: &self.backed,
            statements: &self.statements,
            stops: &registers.stops,
            policy: &registers.policy,
        };
        let grant = settle(case, books, now)?;
        Ok(Permit {
            amount_used: self.backed.leaves.minor_units(),
            instruction: self.order.hash,
            instruction_id: self.order.id,
            op: self.order.op,
            request_key: self.order.request_key,
            grant,
            uses: self.backed.uses,
            statements: self.statements,
        })
    }
}
