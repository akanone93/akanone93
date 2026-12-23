// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules hold in this repository, and each known way around them is refused.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod expected;
mod refused_borders;
mod refused_features;
mod refused_floats;
mod refused_settings;
mod repository;

/// Pairs of path and content.
fn files(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect()
}
