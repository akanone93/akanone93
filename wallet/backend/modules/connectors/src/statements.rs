// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is proven with the proofs library. This module checks and never signs.

use proofs::{CellId, Env, Keys};

/// The keys and names with which statements are proven.
#[derive(Clone)]
pub struct Trust {
    /// The cell.
    pub cell: CellId,
    /// Its environment.
    pub env: Env,
    /// Identity of `engine`, which signs instructions and reads the statements of programs.
    pub engine: String,
    /// Identity of the guard, which signs permits.
    pub guard: String,
    /// The public keys of engine, guard and programs.
    pub keys: Keys,
}
