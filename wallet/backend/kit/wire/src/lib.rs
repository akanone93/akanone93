// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every program of a cell shares with the programs of the edge: its configuration, its
//! start, TLS between parts, one call to another part, its health, and the listener for callers
//! from outside. Nothing here reaches a database or keeps anything (`ARC-080`).

pub mod base64;
pub mod call;
pub mod config;
pub mod health;
#[cfg(feature = "public")]
pub mod public;
pub mod run;
pub mod seal;
pub mod sound;
pub mod tls;
