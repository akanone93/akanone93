// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The comparison of a request with its instruction and its permit, before money leaves.

use core::fmt;

use crate::kinds::exit::{Instruction, Permit};
use crate::statement::{Checked, Statement};
use crate::words::{Amount, Currency, Hash, Text};
use crate::{Instant, Refusal};

/// What a request asks of the external system, in the words of the instruction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Asked<'a> {
    /// The connector that is about to send: the registered name that the program has of itself,
    /// never one from the message. None for cash.
    pub connector: Option<&'a Text>,
    /// The operation. None for cash.
    pub op: Option<&'a Text>,
    /// The key of the call.
    pub request_key: &'a Text,
    /// The amount.
    pub amount: Amount,
    /// The currency.
    pub currency: &'a Currency,
    /// The destination in its machine form.
    pub to: &'a Text,
}

/// A request that moves money outside. The program that sends it says what it asks, read from the
/// finished request itself.
pub trait Outgoing {
    /// What the request asks.
    fn asks(&self) -> Asked<'_>;
}

/// A request with a valid instruction and a valid permit that fit each other and the request. It
/// exists only after [`Permitted::check`]. The function that sends to an external system takes it
/// and sends the request that it holds. It cannot be copied.
pub struct Permitted<C> {
    request: C,
    instruction: Statement<Checked<Instruction>>,
    permit: Statement<Checked<Permit>>,
}

impl<C: Outgoing> Permitted<C> {
    /// Compares the three. Both statements were checked before, by the part that asks here.
    ///
    /// # Errors
    /// [`Refusal::Permit`] if the permit is for another instruction, or if one value of permit,
    /// instruction or request differs; [`Refusal::Time`] from `not_after` on.
    pub fn check(
        request: C,
        instruction: Statement<Checked<Instruction>>,
        permit: Statement<Checked<Permit>>,
        now: Instant,
    ) -> Result<Self, Refusal> {
        let (wanted, allowed) = (instruction.body(), permit.body());
        let ordered = Asked {
            connector: wanted.connector.as_ref(),
            op: wanted.op.as_ref(),
            request_key: &wanted.request_key,
            amount: wanted.amount,
            currency: &wanted.currency,
            to: &wanted.to,
        };
        let copied = Asked {
            connector: allowed.connector.as_ref(),
            op: allowed.op.as_ref(),
            request_key: &allowed.request_key,
            amount: allowed.amount,
            currency: &allowed.currency,
            to: &wanted.to,
        };
        let (made, given) = (instruction.common(), permit.common());
        let fits = allowed.instruction == instruction.hash()
            && allowed.to_hash == Hash::of(wanted.to.as_str().as_bytes())
            && copied == ordered
            && request.asks() == ordered
            && given.exp == wanted.not_after
            && given.cell == made.cell
            && given.env == made.env;
        if !fits {
            return Err(Refusal::Permit);
        }
        if now >= wanted.not_after {
            return Err(Refusal::Time);
        }
        Ok(Self {
            request,
            instruction,
            permit,
        })
    }

    /// The request, to be sent as it is.
    #[must_use]
    pub const fn request(&self) -> &C {
        &self.request
    }

    /// The instruction of the engine.
    #[must_use]
    pub const fn instruction(&self) -> &Statement<Checked<Instruction>> {
        &self.instruction
    }

    /// The permit of the guard.
    #[must_use]
    pub const fn permit(&self) -> &Statement<Checked<Permit>> {
        &self.permit
    }
}

/// Prints nothing of the request.
impl<C> fmt::Debug for Permitted<C> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Permitted(..)")
    }
}
