// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the start of the real watch needs of the test beside it.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command};

pub use crate::authority::{Authority, NOW};
pub use crate::world::{CELL, free as free_port, home};

/// The program, killed with its test also when the test fails.
pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// An installation that starts the watch for itself.
pub struct Installation {
    pub folder: PathBuf,
    pub authority: Authority,
}

pub fn database_address() -> SocketAddr {
    let name = format!("wallet-testdb-{}", std::process::id());
    let out = Command::new("docker")
        .args(["port", &name, "5432/tcp"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().next().unwrap().parse().unwrap()
}
