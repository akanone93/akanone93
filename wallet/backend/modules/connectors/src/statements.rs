// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is proven with the proofs library (`CNX-022` to `CNX-024`). This module checks what
//! program and gate check again, and it never signs.

use kit_ids::Instant;
use proofs::{
    Amount, Asked, CellId, Checked, Connector, Currency, Env, Expected, Instruction, Keys, Kind,
    Outgoing, Permit, Permitted, Seen, SeenResult, Single, Statement, Stop, StopAction, Text,
    Tolerance, Word,
};

/// How far a statement may be dated ahead of the clock of the cell.
const AHEAD_MS: u64 = 5_000;

/// The keys and names with which statements are proven.
#[derive(Clone)]
pub struct Trust {
    /// The cell.
    pub cell: CellId,
    /// Its environment.
    pub env: Env,
    /// Identity of `engine`, which signs instructions and reads the statements of programs.
    pub engine: String,
    /// Identity of this part, to which stop orders are addressed.
    pub part: String,
    /// Identity of the watch, which signs stop orders.
    pub watch: String,
    /// Identity of the guard, which signs permits.
    pub guard: String,
    /// The public keys of engine, guard and programs.
    pub keys: Keys,
}

/// The call that an instruction and a permit must be for.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    /// Identity of the program, to which both are addressed.
    pub program: &'a str,
    /// Connector.
    pub connector: &'a str,
    /// Operation.
    pub operation: &'a str,
    /// Key of the request.
    pub request_key: &'a str,
}

/// What a proven instruction and its permit order. Nothing of the destination is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// `itr_` ID.
    pub instruction_id: String,
    /// `prm_` ID.
    pub permit_id: String,
    /// The movement or approval.
    pub movement: String,
    /// The way by which money leaves.
    pub exit: String,
    /// Amount in the smallest unit.
    pub amount: u64,
    /// Currency.
    pub currency: String,
    /// The instant from which nothing may leave, in milliseconds.
    pub not_after_ms: u64,
    /// Hash of the complete instruction.
    pub instruction_hash: [u8; 32],
    /// Hash of the complete permit.
    pub permit_hash: [u8; 32],
}

/// The request as the call has it: connector, operation and key are never taken from the
/// statements that are checked against it.
struct Request {
    connector: Text,
    operation: Text,
    key: Text,
    amount: Amount,
    currency: Currency,
    to: Text,
}

impl Outgoing for Request {
    fn asks(&self) -> Asked<'_> {
        Asked {
            connector: Some(&self.connector),
            op: Some(&self.operation),
            request_key: &self.key,
            amount: self.amount,
            currency: &self.currency,
            to: &self.to,
        }
    }
}

impl Trust {
    fn checked<T: Single + Kind>(
        &self,
        text: &str,
        issuer: &str,
        audience: &str,
        now: proofs::Instant,
    ) -> Option<Statement<Checked<T>>> {
        let expected = Expected {
            issuer,
            audience,
            cell: &self.cell,
            env: self.env,
            now,
            tolerance: Tolerance::from_millis(AHEAD_MS).ok()?,
        };
        let statement = Statement::received(text.to_owned());
        let unused = statement.verify::<T>(&expected, &self.keys).ok()?;
        // The register of first use is the call log, which holds each instruction and permit
        // once: the database refuses a second call with either.
        let entry = unused.entry();
        unused.use_once(entry.entered()).ok()
    }

    /// Proves that instruction and permit are genuine, valid now, for each other and for this
    /// call; `None` otherwise, without saying why.
    #[must_use]
    pub fn order(
        &self,
        wanted: Wanted<'_>,
        instruction: &str,
        permit: &str,
        now: Instant,
    ) -> Option<Order> {
        let now = proofs_instant(now)?;
        let program = wanted.program;
        let instruction = self.checked::<Instruction>(instruction, &self.engine, program, now)?;
        let permit = self.checked::<Permit>(permit, &self.guard, program, now)?;
        let body = instruction.body();
        let request = Request {
            connector: Text::read(wanted.connector).ok()?,
            operation: Text::read(wanted.operation).ok()?,
            key: Text::read(wanted.request_key).ok()?,
            amount: body.amount,
            currency: body.currency.clone(),
            to: body.to.clone(),
        };
        let proven = Permitted::check(request, instruction, permit, now).ok()?;
        let (instruction, permit) = (proven.instruction(), proven.permit());
        let body = instruction.body();
        Some(Order {
            instruction_id: instruction.common().jti.as_str().to_owned(),
            permit_id: permit.common().jti.as_str().to_owned(),
            movement: body.movement.write(),
            exit: body.exit.write(),
            amount: body.amount.minor_units(),
            currency: body.currency.write(),
            not_after_ms: body.not_after.as_millis(),
            instruction_hash: *instruction.hash().as_bytes(),
            permit_hash: *permit.hash().as_bytes(),
        })
    }

    /// A stop order of the watch that restricts: its number, what it acts on and its end.
    /// `None` for one that is not proven, and for a lift, which needs more than the watch.
    #[must_use]
    pub fn stop(&self, statement: &str, now: Instant) -> Option<(u64, String, Option<u64>)> {
        let now = proofs_instant(now)?;
        let statement = self.checked::<Stop>(statement, &self.watch, &self.part, now)?;
        let body = statement.body();
        let StopAction::Restrict(order) = &body.action else {
            return None;
        };
        let until = body.until.map(proofs::Instant::as_millis);
        Some((body.n, order.scope.write(), until))
    }

    /// What the program has seen about this instruction and permit: the result of a statement
    /// `outcome` that is genuine, of this connector and names exactly both; `None` otherwise.
    #[must_use]
    pub fn outcome(
        &self,
        program: &str,
        connector: &str,
        (instruction, permit): (&[u8], &[u8]),
        statement: &str,
        now: Instant,
    ) -> Option<(SeenResult, String)> {
        let now = proofs_instant(now)?;
        let statement = self.checked::<Connector>(statement, program, &self.engine, now)?;
        let body = statement.body();
        let Seen::Outcome(seen) = &body.seen else {
            return None;
        };
        let same = body.connector.as_str() == connector
            && seen.instruction.as_bytes()[..] == *instruction
            && seen.permit.as_bytes()[..] == *permit;
        same.then(|| (seen.result, body.external_ref.as_str().to_owned()))
    }
}

fn proofs_instant(now: Instant) -> Option<proofs::Instant> {
    proofs::Instant::from_millis(u64::try_from(now.unix_millis()).ok()?).ok()
}
