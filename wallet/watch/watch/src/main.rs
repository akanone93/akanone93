// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-watch`.
//! The connection of the parts, the key service and the network of an installation is not part of this
//! build, so the program refuses to start: without it no part would get a cover.

fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}
