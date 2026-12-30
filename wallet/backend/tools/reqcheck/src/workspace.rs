// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rules of the workspaces themselves: every crate is compiled with the same strict lints, the
//! settings are shared, exceptions carry a reason, and wallet system and platform use each other
//! only as documented. The tests apply the rules to the repository.

pub mod borders;
pub mod exceptions;
pub mod features;
pub mod floats;
pub mod libraries;
pub mod listing;
pub mod manifests;
pub mod rust_tokens;
pub mod settings;
pub mod toml;

#[cfg(test)]
mod tests;
