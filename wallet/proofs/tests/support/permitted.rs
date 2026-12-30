// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A request to an external system with its instruction and its permit.

use proofs::{
    Amount, Asked, Checked, Common, Currency, Expected, Hash, Instruction, Key, Keys, Outgoing,
    Permit, Statement, Text,
};

use super::{CELL, ED25519, Judged, Register, expected, unhex, w};

/// The request as a connector program would have it.
#[derive(Clone, PartialEq, Eq)]
pub struct Transfer {
    pub connector: Option<Text>,
    pub op: Option<Text>,
    pub request_key: Text,
    pub amount: Amount,
    pub currency: Currency,
    pub to: Text,
}

impl Outgoing for Transfer {
    fn asks(&self) -> Asked<'_> {
        Asked {
            connector: self.connector.as_ref(),
            op: self.op.as_ref(),
            request_key: &self.request_key,
            amount: self.amount,
            currency: &self.currency,
            to: &self.to,
        }
    }
}

pub fn request_for(instruction: &Instruction) -> Transfer {
    Transfer {
        connector: instruction.connector.clone(),
        op: instruction.op.clone(),
        request_key: instruction.request_key.clone(),
        amount: instruction.amount,
        currency: instruction.currency.clone(),
        to: instruction.to.clone(),
    }
}

pub fn permit_for(instruction: &Instruction, statement: Hash) -> Permit {
    Permit {
        instruction: statement,
        request_key: instruction.request_key.clone(),
        connector: instruction.connector.clone(),
        op: instruction.op.clone(),
        amount: instruction.amount,
        currency: instruction.currency.clone(),
        to_hash: Hash::of(instruction.to.as_str().as_bytes()),
    }
}

/// Makes a statement and checks it as a receiver that expects exactly this. Ed25519 gives the same
/// signature each time, so the hash of the complete statement stays the same.
pub fn checked_by<T: Judged>(
    expected: &Expected<'_>,
    common: &Common,
    body: &T,
) -> Statement<Checked<T>> {
    let key = Key::new::<T>(
        w(ED25519.kid),
        ED25519.alg,
        common.iss.clone(),
        expected.cell.clone(),
        expected.env,
        &unhex(ED25519.public),
    );
    let keys = Keys::new(vec![key.unwrap()]).unwrap();
    T::judge(
        ED25519.make(common, body),
        None,
        expected,
        &keys,
        Register::First,
    )
    .unwrap()
}

pub fn checked<T: Judged>(common: &Common, body: &T) -> Statement<Checked<T>> {
    let cell = w(CELL);
    checked_by(&expected(&cell), common, body)
}
