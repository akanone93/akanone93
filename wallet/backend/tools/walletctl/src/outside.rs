// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one place where `walletctl` starts another program: those of the database server for a
//! restore, and the program of a part. No value goes into their arguments or environment that
//! is secret, and nothing of their output is printed.

use std::ffi::OsStr;
use std::path::Path;

/// A program with no environment and no input or output, in a process group of its own.
#[expect(
    clippy::disallowed_types,
    reason = "walletctl is the step that starts database servers and programs of parts"
)]
pub(crate) fn command(program: &Path, arguments: &[&OsStr]) -> std::process::Command {
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(program);
    command
        .args(arguments)
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0);
    command
}

/// Whether the program ran and answered that it held.
pub(crate) fn succeeds(program: &Path, arguments: &[&OsStr]) -> bool {
    command(program, arguments)
        .status()
        .is_ok_and(|status| status.success())
}
