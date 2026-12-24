// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a test reads of the registered destinations.

use proofs::{Exit, Hash};

use super::{Clock, Guard, Registered, Signer};

impl<S: Signer, C: Clock> Guard<S, C> {
    /// What the decision is given for a payment to this account over this exit.
    pub(crate) async fn destination_at(&self, to: &str, exit: Exit) -> Option<Registered> {
        self.check_registers().await.ok()?;
        let to = Hash::of(to.as_bytes());
        self.proven
            .lock()
            .await
            .destination(to, exit)
            .map(|held| held.entry.clone())
    }
}
