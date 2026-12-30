// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module itself.

use std::sync::Arc;

use kit_db::{RowId, Tx};
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};

use crate::ChainKey;
use crate::ports::{Configuration, Outbox};
use crate::queries::LockAccounts;
use crate::{Fault, LedgerEvent, Settings};

/// The ledger. It keeps nothing in memory; everything stands in the database.
#[derive(Clone)]
pub struct Ledger {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    configuration: Arc<dyn Configuration>,
    outbox: Arc<dyn Outbox>,
    pub(crate) key: Option<Arc<dyn ChainKey>>,
    pub(crate) boundaries: Boundaries,
}

impl Ledger {
    /// Hands the module boundaries that tell a test of each step (`VER-050`).
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// A ledger with these settings. Clock and random source are used for new IDs only; every
    /// time that is stored comes from the database (`LED-016`).
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        configuration: Arc<dyn Configuration>,
        outbox: Arc<dyn Outbox>,
    ) -> Self {
        Self {
            clock,
            random,
            configuration,
            outbox,
            key: None,
            boundaries: Boundaries::default(),
        }
    }

    /// The same ledger with its chain key. Without it nothing is sealed, and no proof over
    /// sealed journals ends.
    #[must_use]
    pub fn with_chain_key(mut self, key: Arc<dyn ChainKey>) -> Self {
        self.key = Some(key);
        self
    }

    pub(crate) fn settings(&self) -> Arc<Settings> {
        self.configuration.current()
    }

    pub(crate) async fn tell(&self, tx: &mut Tx<'_>, event: LedgerEvent) -> Result<(), Fault> {
        Ok(self.outbox.write(tx, event).await?)
    }

    /// Locks accounts in the fixed order. Every function that changes money does this first.
    pub(crate) async fn lock_rows(&self, tx: &mut Tx<'_>, accounts: &[RowId]) -> Result<(), Fault> {
        tx.lock::<LockAccounts>(accounts).await?;
        Ok(())
    }
}
