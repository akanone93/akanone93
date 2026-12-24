// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one way to a decision: all facts in, a permit or a refusal out.

use proofs::{Hash, Instant, InstructionId, Text};

use super::settle::{Books, Case, Grant, Refused, settle};
use super::{Use, examine, facts::Registers, order};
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
    let Facts {
        home,
        now,
        request,
        registers,
        books,
    } = *facts;
    let acts = registers.policy.effective_at.is_some_and(|at| at <= now);
    let mut desk = Desk::new(home, now);
    let order = order::open(&mut desk, &request.instruction)?;
    if !acts {
        return Err(GuardError::GuardUnavailable.into());
    }
    let backed = examine(&mut desk, &order, request, registers)?;
    let case = Case {
        home,
        order: &order,
        backed: &backed,
        statements: &desk.used,
        stops: &registers.stops,
        policy: &registers.policy,
    };
    let grant = settle(case, books, now)?;
    Ok(Permit {
        instruction: order.hash,
        instruction_id: order.id,
        op: order.op,
        request_key: order.request_key,
        grant,
        uses: backed.uses,
        statements: desk.used,
    })
}
