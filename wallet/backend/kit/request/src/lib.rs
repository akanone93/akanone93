// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The frame of every program: who may call it, on whose behalf, and how often.
//!
//! - [`Part`] and [`permits`]: the call table, from the module map;
//! - [`admit`]: a caller is what its certificate names;
//! - [`Checker`] and [`Passed`]: the pass of a request, which every part checks itself;
//! - [`record`]: the nonce of a pass counts once, in the database of the part that changes;
//! - [`Purposes`]: what a call without a person may read, and how much of it;
//! - [`Floods`], [`Pool`], [`Outside`], [`Edge`]: what is refused under load;
//! - [`read_body`], [`deadline`], [`page`], [`output`]: input and output;
//! - [`serve`]: the handler between a transport and a module.
//!
//! The network itself stands behind [`Certificate`], [`Registers`] and [`SharedCount`].

mod peer;
mod table;

pub use peer::{Certificate, Home, LONGEST_CERTIFICATE, Peer, admit};
pub use table::{Edge as EdgePart, Part, belongs, may_call, passes_on, permits};
