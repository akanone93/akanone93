// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Identifiers, references, codes for a camera, time and masks.
//!
//! Foreign text becomes a type of this crate only through a `parse` or `read` function, which
//! refuses every form it does not know.
//!
//! An ID of one kind cannot be used as another:
//!
//! ```compile_fail
//! fn pay(_: kit_ids::WalletId) {}
//! fn wrong(party: kit_ids::PartyId) {
//!     pay(party);
//! }
//! ```
//!
//! A payer code is a credential and has no `Display`:
//!
//! ```compile_fail
//! // Verifies: ARC-091, SCR-161.
//! fn show(code: &kit_ids::PayerCode) -> String {
//!     code.to_string()
//! }
//! ```
//!
//! A wallet number, a token and a payer code leave their type only for a purpose of a list:
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! fn show(number: &kit_ids::WalletNumber) -> &str {
//!     number.reveal_for("receipt")
//! }
//! ```

mod base32;
mod camera;
mod emvco;
mod entity;
mod error;
mod mask;
mod number;
mod ports;
mod reference;
mod till;
mod time;
mod token;

use kit_class::Purpose;

/// Reading a protected value inside this crate, to check it or to write it into another one.
struct Inside;

impl Purpose for Inside {
    fn name(&self) -> &'static str {
        "kit_ids"
    }
}

pub use camera::{CameraCode, CodeForm, InstitutionCode, MAX_CODE_BYTES, ScannedCode, WebBase};
pub use entity::*;
pub use error::{CodeError, IdError};
pub use kit_money::{Instant, NotAnInstant};
pub use mask::{Masked, mask_account, mask_card, mask_name, mask_phone};
pub use number::{ShortNumber, WalletNumber};
pub use ports::{Clock, Random, SystemClock, SystemRandom};
#[cfg(feature = "testing")]
pub use ports::{FixedClock, SeededRandom};
pub use reference::MovementReference;
pub use till::{TillPayment, TillPicture, TillTarget};
pub use time::{BusinessDate, BusinessZone, CalendarDate, ClosingTime};
pub use token::{PayerCode, RandomToken};
