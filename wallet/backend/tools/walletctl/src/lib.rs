// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `walletctl`: procedures of a cell as tested program steps. `cell create` builds an empty cell
//! from a signed release (CFG-090, CFG-091); `cell restore`, `cell replay`, `part replace` and
//! `part rollback` are procedures of recovery §6; `cell migrate` brings the database of a finished
//! one to the migrations of this program; `cell prepare` builds an empty
//! cell, tests it and throws it away (RCV-013); `ledger prove` runs the full proof on any copy of
//! a database and signs what it found (LED-064). Neither asks a person anything in between.

mod compare;
mod create;
mod fault;
mod keys;
mod outside;
mod part;
mod plan;
mod prepare;
mod prove;
mod replay;
mod restore;
mod server;
mod set;

use std::ffi::OsString;
use std::path::Path;

pub use compare::{Compared, Finding, compare, judge};
pub use create::{Made, create, migrate};
pub use fault::Fault;
pub use part::{Change, change};
pub use plan::{Outside, Plan};
pub use prepare::{Prepared, prepare};
pub use prove::{Proven, prove, statement, verify};
pub use replay::replay;
pub use restore::{From, numbers, restore};
pub use set::{file_message, first_set};

/// Runs one procedure and answers what it prints.
///
/// # Errors
/// The first step that did not hold, without any value.
pub async fn run(words: &[OsString]) -> Result<String, Fault> {
    let words: Option<Vec<&str>> = words.iter().map(|word| word.to_str()).collect();
    match words.as_deref() {
        Some(["cell", "create", file]) => {
            let made = create(&Plan::cell(Path::new(file))?).await?;
            Ok(format!("cell created: {} migrations\n", made.migrations))
        }
        Some(["cell", "migrate", file]) => {
            let made = migrate(&Plan::proof(Path::new(file))?).await?;
            Ok(format!("cell migrated: {} migrations\n", made.migrations))
        }
        Some(["cell", "prepare", file]) => {
            let prepared = Box::pin(prepare(&Plan::cell(Path::new(file))?)).await?;
            if prepared.succeeded {
                Ok(prepared.signed)
            } else {
                Err(Fault::Differences(prepared.signed))
            }
        }
        Some(["cell", "compare", file]) => {
            let compared = compare(&Plan::outside(Path::new(file))?).await?;
            if compared.agrees {
                Ok(compared.signed)
            } else {
                Err(Fault::Differences(compared.signed))
            }
        }
        Some(["ledger", "prove", file]) => {
            let proven = prove(&Plan::proof(Path::new(file))?).await?;
            let text = proven.signed.clone();
            if proven.succeeded {
                Ok(text)
            } else {
                Err(Fault::Differences(text))
            }
        }
        Some(["cell", "numbers", file]) => {
            let (plan, manifest) = Plan::numbers(Path::new(file))?;
            numbers(&plan, &manifest).await
        }
        Some(["cell", "restore", file]) => {
            let (plan, from) = Plan::restore(Path::new(file))?;
            told(Box::pin(restore(&plan, &from)).await?)
        }
        Some(["cell", "replay", file]) => {
            let (plan, minute) = Plan::replay(Path::new(file))?;
            told(replay(&plan, minute).await?)
        }
        Some(["part", word @ ("replace" | "rollback"), file]) => {
            let wanted = Change::read(Path::new(file))?;
            change(&wanted, *word == "rollback").await
        }
        _ => Err(Fault::Usage),
    }
}

/// A result that does not hold ends the call with its own exit code.
fn told(done: Proven) -> Result<String, Fault> {
    if done.succeeded {
        Ok(done.signed)
    } else {
        Err(Fault::Differences(done.signed))
    }
}
