// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN service: the only place where a PIN is opened and compared.

mod argon2id;
mod envelope;
mod outside;
mod secret;

pub use envelope::EnvelopeKey;
pub use outside::{
    Guard, KeyFault, KeyService, Machine, NoSource, NotConfirmed, PinReport, Source,
};
pub use secret::Pin;

#[cfg(test)]
extern crate self as wallet_pin;
#[cfg(test)]
#[path = "../tests/support/keys.rs"]
mod test_keys;
#[cfg(test)]
#[path = "../tests/support/seal.rs"]
mod test_seal;
