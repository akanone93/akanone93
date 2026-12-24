// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way in which a receiver checks each type, and a register that says what a test wants.

use proofs::{
    Checked, Connector, Cover, Expected, Gate, Hash, Instruction, Keys, Kind, Permit, PinProof,
    Refusal, RegisterEntry, Root, Session, Software, StaffKeys, StaffSession, Statement, Stop,
    Unchecked, Usage, UssdInput, Witness,
};

use super::meaning::Meaning;

/// What the register says about whatever it is asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Register {
    First,
    SameBytes,
    OtherBytes,
    Silent,
}

impl Register {
    pub fn read(text: &str) -> Self {
        [Self::First, Self::SameBytes, Self::OtherBytes, Self::Silent]
            .into_iter()
            .find(|answer| answer.text() == text)
            .unwrap_or_else(|| panic!("{text}"))
    }

    pub const fn text(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::SameBytes => "same_bytes",
            Self::OtherBytes => "other_bytes",
            Self::Silent => "no_answer",
        }
    }

    pub fn answers<N>(self, entry: RegisterEntry<N>) -> Usage<N> {
        match self {
            Self::First => entry.entered(),
            Self::SameBytes => {
                let hash = entry.hash();
                entry.found(hash)
            }
            Self::OtherBytes => entry.found(Hash::of(b"other bytes")),
            Self::Silent => entry.unanswered(),
        }
    }
}

/// A type with the only check that the library has for it. `second` is the statement with the
/// other signature, for the type that needs one.
pub trait Judged: Kind + Clone + PartialEq + Meaning {
    fn judge(
        text: Statement<Unchecked>,
        second: Option<&Statement<Unchecked>>,
        expected: &Expected<'_>,
        keys: &Keys,
        register: Register,
    ) -> Result<Statement<Checked<Self>>, Refusal>;
}

macro_rules! judged {
    ($check:ident: $($name:ty),+) => {$(
        impl Judged for $name {
            fn judge(
                text: Statement<Unchecked>,
                second: Option<&Statement<Unchecked>>,
                expected: &Expected<'_>,
                keys: &Keys,
                register: Register,
            ) -> Result<Statement<Checked<Self>>, Refusal> {
                $check(text, second, expected, keys, register)
            }
        }
    )+};
}

judged!(once: Instruction, Permit, Gate, Connector, Cover, Stop, Root, Witness, PinProof,
    UssdInput, Software);
judged!(token: Session, StaffSession);
judged!(both: StaffKeys);

fn once<T: proofs::Single>(
    text: Statement<Unchecked>,
    second: Option<&Statement<Unchecked>>,
    expected: &Expected<'_>,
    keys: &Keys,
    register: Register,
) -> Result<Statement<Checked<T>>, Refusal> {
    assert!(second.is_none(), "one signature is enough");
    text.check(expected, keys, |entry| register.answers(entry))
}

fn token<T: proofs::Token>(
    text: Statement<Unchecked>,
    second: Option<&Statement<Unchecked>>,
    expected: &Expected<'_>,
    keys: &Keys,
    _: Register,
) -> Result<Statement<Checked<T>>, Refusal> {
    assert!(second.is_none(), "one signature is enough");
    text.check_token(expected, keys)
}

fn both<T: proofs::Paired>(
    text: Statement<Unchecked>,
    second: Option<&Statement<Unchecked>>,
    expected: &Expected<'_>,
    keys: &Keys,
    register: Register,
) -> Result<Statement<Checked<T>>, Refusal> {
    let second = second.expect("the second signature");
    let unused = text.verify_both(second, expected, keys)?;
    let usage = register.answers(unused.entry());
    unused.use_once(usage)
}
