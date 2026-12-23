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
//! fn show(code: &kit_ids::PayerCode) -> String {
//!     code.to_string()
//! }
//! ```

mod base32;
mod camera;
mod entity;
mod error;
mod mask;
mod number;
mod ports;
mod reference;
mod time;
mod token;

pub use camera::{CameraCode, CodeForm, InstitutionCode, MAX_CODE_BYTES, RequestedAmount, WebBase};
pub use entity::*;
pub use error::{CodeError, IdError};
pub use kit_money::{Instant, NotAnInstant};
pub use mask::{Masked, mask_account, mask_card, mask_name, mask_phone};
pub use number::{ShortNumber, WalletNumber};
pub use ports::{Clock, Random, SystemClock, SystemRandom};
#[cfg(feature = "testing")]
pub use ports::{FixedClock, SeededRandom};
pub use reference::MovementReference;
pub use time::{BusinessDate, BusinessZone, CalendarDate, ClosingTime};
pub use token::{PayerCode, RandomToken};
