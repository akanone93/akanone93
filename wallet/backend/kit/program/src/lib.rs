// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The frame of every program: configuration ([`config`]), certificates and TLS between parts
//! ([`tls`]), the server and the caller of the interfaces ([`server`], [`client`]), health
//! ([`health`]), the signing of session tokens ([`signing`]) and the one order of start and
//! stop ([`run`]).

mod admission;
pub mod alerts;
pub mod applied;
pub mod approved;
pub mod ask;
pub mod client;
pub mod ground;
pub mod inside;
pub mod jobs;
mod known;
pub mod lists;
pub mod news;
pub mod orders;
pub mod part;
pub mod publish;
mod purposed;
pub mod relay;
pub mod rights;
pub mod server;
pub mod shared;
pub mod signed;
pub mod signing;
pub mod staffed;
mod stopped;

pub use kit_wire::{config, health, run, tls};
