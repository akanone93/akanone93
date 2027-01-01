// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution has released, as a program holds it (`CFG-110` to `113`): the signed
//! country pack, the newest snapshot of `configuration`, and what a module makes of them.
//!
//! A program asks for the snapshot itself, checks every signature itself, and makes the values
//! of its module anew when a snapshot or a new day changes them. A call keeps what it began
//! with, because it takes the values once.

mod absent;
mod chosen;
mod following;
mod house;
mod live;
mod residency;
mod served;
mod source;

pub use chosen::{Chosen, Shaped, span};
pub use house::{House, OWN, Own, Place};
pub use live::Live;
pub use residency::{Residency, Use};
pub use served::Served;
pub use source::{KEYS, Release, Standing};
