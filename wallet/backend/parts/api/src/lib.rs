// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part `api`: what stands between the plugin platform and the cell
//! ([platform](../../../../docs/platform-integration.md)). A library with the decisions and one
//! thin place for connections.
//!
//! - [`Api`]: what is refused and what goes on to the part that acts;
//! - [`demand`]: the protections that the declaration of an operation names;
//! - [`sealed`], [`hpke`]: the form of a sealed call;
//! - [`Ring`], [`KeyDocument`]: the channel keys and the document that publishes them;
//! - [`connect`]: the rule of the connections to the platform.
//!
//! The platform, the shared store, the key service and the cell root stand behind traits.

mod arrival;
mod assertion;
mod b64;
mod channel;
pub mod connect;
mod document;
mod gate;
pub mod hpke;
mod jose;
mod keyset;
mod network;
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
pub use network::{NETWORK_HEADER, set_network};
pub use protect::{Shown, demand, reachable};
pub use shared::{Shared, Used};
