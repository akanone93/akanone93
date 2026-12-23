// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN service: the only place where a PIN is opened and compared.

mod argon2id;
mod content;
mod envelope;
mod error;
mod flows;
mod listed;
mod outside;
mod request;
mod rules;
mod secret;
mod service;
mod settings;
mod staff;
mod store;

pub use envelope::EnvelopeKey;
pub use error::{Missing, PinError};
pub use outside::{
    Guard, KeyFault, KeyService, Machine, NoSource, NotConfirmed, PinReport, Source,
};
pub use request::{
    CallKey, CheckPin, Entry, GetNumber, GivenProof, List, ListChange, ListEntry, Maker, Number,
    PhoneEvidence, PinSet, PinState, SetPin, StateOfPin,
};
pub use rules::weak::Personal;
pub use secret::Pin;
pub use service::{Part, PartKey, PinService, Setup};
pub use staff::{StaffEvidence, WebPlace, WebPlaces};
pub use store::{MIGRATIONS, pool};

#[cfg(test)]
extern crate self as wallet_pin;
#[cfg(test)]
#[path = "../tests/support/keys.rs"]
mod test_keys;
#[cfg(test)]
#[path = "../tests/support/seal.rs"]
mod test_seal;
