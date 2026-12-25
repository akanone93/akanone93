// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What all instances of `api` keep together. The part holds no database (`ARC-080`), so this
//! stands behind a trait.

use std::future::Future;

use kit_contract::Assurance;
use proofs::Hash;

/// What a used ID belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Used {
    /// An assertion of the platform (`PLT-002`).
    Assertion,
    /// The nonce of a pass: the same call by either way counts once (`PLT-070`, `PLT-074`).
    Pass,
}

/// The shared store.
pub trait Shared: Send + Sync {
    /// Notes an ID until the instant given, in milliseconds. `true` for the first use of all
    /// instances, in one step; nothing if the store cannot tell.
    fn first_use(
        &self,
        kind: Used,
        id: &[u8],
        until: i64,
    ) -> impl Future<Output = Option<bool>> + Send;

    /// Keeps the level that the platform has stated for the device of this phone key.
    fn keep_level(&self, key: &Hash, level: Assurance, at: i64) -> impl Future<Output = ()> + Send;

    /// The level that was last kept, with its instant; nothing if unknown.
    fn last_level(&self, key: &Hash) -> impl Future<Output = Option<(Assurance, i64)>> + Send;
}
