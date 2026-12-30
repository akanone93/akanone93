// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-tap <database> <slot> <publication>`: the connection comes from the environment.
//! The connection to the collector of an installation is not part of this build, so the program
//! refuses to start: a tap that read the stream without storing it would lose changes.

fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}
