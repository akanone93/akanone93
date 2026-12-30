// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The statements `hold` and `payee` (§4.2).

use crate::{Class, Outcome, Program};

/// What an answer reports beside the outcome of an instruction.
pub enum Attest<'a> {
    /// The system of the bank has reserved money.
    Hold {
        /// The account.
        account: &'a str,
        /// The movement.
        movement: &'a str,
        /// Amount in minor units.
        amount: u64,
        /// Currency.
        currency: &'a str,
        /// Until when.
        until_ms: u64,
    },
    /// The answer to a name check.
    Payee {
        /// The destination.
        to: &'a str,
        /// The name as it was given back, empty where none was.
        name: &'a str,
        /// `match`, `close_match`, `no_match` or `not_possible`.
        result: &'a str,
    },
}

impl Program {
    /// Adds the statement `hold` or `payee` to an answer that reports one, from the facts that
    /// the connector has read in it.
    pub fn attest<A>(&self, outcome: &mut Outcome<A>, facts: &Attest<'_>, now_ms: u64) {
        let answer = outcome.record.as_ref().and_then(|r| r.answer_hash);
        let (Some(signing), Some(raw_hash), Some(reference)) =
            (&self.signing, answer, outcome.external_ref.as_deref())
        else {
            return;
        };
        if outcome.class != Class::Done {
            return;
        }
        let names = (&*self.connector_id, reference);
        outcome.statement = match *facts {
            Attest::Hold {
                account,
                movement,
                amount,
                currency,
                until_ms,
            } => signing.hold(
                &self.trust,
                names,
                raw_hash,
                (account, movement),
                (amount, currency, until_ms),
                now_ms,
            ),
            Attest::Payee { to, name, result } => {
                signing.payee(&self.trust, names, raw_hash, (to, name), result, now_ms)
            }
        };
    }
}
