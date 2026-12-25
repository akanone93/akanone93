// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part `api`: what stands between the plugin platform and the cell.

mod arrival;
mod assertion;
mod b64;
mod channel;
mod document;
mod gate;
pub mod hpke;
mod jose;
mod keyset;
mod pass;
mod protect;
pub mod sealed;
mod shared;
pub use arrival::{Arrival, Config, Forward, Outer, Refused};
pub use assertion::{
    ASSERTION_HEADER, ASSERTION_LIFE, ASSERTION_TYPE, Assertion, AssertionFault, CLOCK_DIFFERENCE,
    Registered, Request, request_hash,
};
pub use b64::encode as base64url;
pub use channel::{ACCEPTED, KeyService, Material, Ring, TurnFault, USED};
pub use document::{
    DOCUMENT_TYPE, DocumentFault, KeyDocument, PublicEntry, Purpose, Reader, Root, TrustedRoot,
    known_versions,
};
pub use gate::{Api, LEVEL_KNOWN};
pub use keyset::{ASK_GAP, KEPT, PublishedKeys};
pub use protect::{Shown, demand, reachable};
pub use shared::{Shared, Used};
