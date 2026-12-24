// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in, phones, sessions, confirmations, payer codes and recovery.
//!
//! Other modules see [`IdentityApi`], its types and [`IdentityError`]. Trait, types and the
//! table of operations are generated from `docs/modules/identity.md` and
//! `proto/wallet/v1/identity.proto`.

mod contract;
mod errors;
mod interface;

pub use errors::IdentityError;
pub use interface::*;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// The checks that every implementation of [`IdentityApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, IdentityError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, IdentityError>(bench, OPERATIONS, CASES, &[]).await
    }
}
