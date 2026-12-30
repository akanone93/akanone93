// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A cell for tests and for the machine of a developer. Everything here is made up: the keys of
//! the release follow from a number, so that a run can be repeated, and they protect nothing.

mod certificates;
mod customers;
mod pay;
mod programs;
pub mod release;
mod rules;

use std::path::Path;

pub use pay::{Paid, pay};
pub use programs::{Database, Programs};
use release::Refused;

/// Creates the cell with the program `walletctl` as an installation does.
///
/// # Errors
/// What `walletctl` refuses, or the first rules of `risk` that cannot be written.
#[expect(
    clippy::disallowed_types,
    reason = "a tool of the developer starts programs of his machine"
)]
pub async fn create(
    folder: &Path,
    binaries: &Path,
    database: Database<'_>,
) -> Result<String, Refused> {
    release::write(&folder.join("release"))?;
    let plan = release::plan(database.address, database.name, folder)?;
    let file = folder.join("cell.conf");
    std::fs::write(&file, plan)?;
    let done = std::process::Command::new(binaries.join("walletctl"))
        .args(["cell", "create"])
        .arg(&file)
        .env_clear()
        .output()?;
    if !done.status.success() {
        return Err(String::from_utf8(done.stderr)?.into());
    }
    rules::release(database).await?;
    Ok(String::from_utf8(done.stdout)?)
}
