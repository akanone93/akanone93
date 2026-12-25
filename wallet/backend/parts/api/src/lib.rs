// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part `api`: what stands between the plugin platform and the cell.

mod assertion;
mod b64;
pub mod hpke;
mod jose;
mod keyset;
mod protect;
pub mod sealed;
mod shared;
pub use assertion::{
    ASSERTION_HEADER, ASSERTION_LIFE, ASSERTION_TYPE, Assertion, AssertionFault, CLOCK_DIFFERENCE,
    Registered, Request, request_hash,
};
pub use b64::encode as base64url;
pub use keyset::{ASK_GAP, KEPT, PublishedKeys};
pub use protect::{Shown, demand, reachable};
pub use shared::{Shared, Used};
