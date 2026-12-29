// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Papers that the system gives out: receipts, statements, letters, certificates, contracts and
//! posters. A module says what stands on the paper, the part `worker` draws it, and the key of
//! the module seals it (K-27).

mod form;
mod paper;

pub use form::{Field, Form, FormFault, House, Mark, Part, Shape, Words};
pub use paper::{Block, Column, Look, MOST_INPUT, Paper};

#[cfg(feature = "press")]
mod check;
#[cfg(feature = "press")]
mod der;
#[cfg(feature = "press")]
mod press;
#[cfg(feature = "press")]
mod seal;

#[cfg(feature = "press")]
pub use check::{Checked, check};
#[cfg(feature = "press")]
pub use press::{Press, PressFault, Workshop};
#[cfg(feature = "press")]
pub use seal::{Seal, SealFault, Sealed, sealed};
