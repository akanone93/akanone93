// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Instruction and permit, checked again by the program before anything is written
//! (`CNX-022`). The program never signs them.

use proofs::{
    Amount, Asked, CellId, Currency, Env, Expected, Instruction, Keys, Kind, Outgoing, Permit,
    Permitted, Single, Statement, Text, Tolerance, Word,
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
    /// Identity of `engine`.
    pub engine: String,
    /// Identity of the guard.
    pub guard: String,
    /// Identity of this program, to which both statements are addressed.
    pub program: String,
    /// The public keys of engine and guard.
    pub keys: Keys,
}

/// What a proven instruction and its permit order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ordered {
    /// The instant from which nothing may leave, in milliseconds.
    pub not_after_ms: u64,
    /// Hash of the complete permit, under which its use is remembered.
    pub permit_hash: [u8; 32],
}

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
        now: proofs::Instant,
    ) -> Option<Statement<proofs::Checked<T>>> {
        let expected = Expected {
            issuer,
            audience: &self.program,
            cell: &self.cell,
            env: self.env,
            now,
            tolerance: Tolerance::from_millis(AHEAD_MS).ok()?,
        };
        let statement = Statement::received(text.to_owned());
        let unused = statement.verify::<T>(&expected, &self.keys).ok()?;
        // First use is kept by the program itself, under the hash of the permit.
        let entry = unused.entry();
        unused.use_once(entry.entered()).ok()
    }

    /// Proves that instruction and permit are genuine, valid now, for each other and for
    /// exactly this connector, operation, key, amount, currency and destination.
    #[must_use]
    pub fn order(
        &self,
        (connector, operation, key): (&str, &str, &str),
        (amount, currency, to): (u64, &str, &str),
        (instruction, permit): (&str, &str),
        now_ms: u64,
    ) -> Option<Ordered> {
        let now = proofs::Instant::from_millis(now_ms).ok()?;
        let instruction = self.checked::<Instruction>(instruction, &self.engine, now)?;
        let permit = self.checked::<Permit>(permit, &self.guard, now)?;
        let not_after_ms = instruction.body().not_after.as_millis();
        let request = Request {
            connector: Text::read(connector).ok()?,
            operation: Text::read(operation).ok()?,
            key: Text::read(key).ok()?,
            amount: Amount::new(amount).ok()?,
            currency: Currency::read(currency).ok()?,
            to: Text::read(to).ok()?,
        };
        let proven = Permitted::check(request, instruction, permit, now).ok()?;
        Some(Ordered {
            not_after_ms,
            permit_hash: *proven.permit().hash().as_bytes(),
        })
    }
}
