// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module itself.

use std::sync::Arc;

use kit_db::{RowId, Tx};
use kit_ids::{Clock, Random};

use crate::ports::{Configuration, Event, Outbox};
use crate::queries::LockAccounts;
use crate::{Fault, Settings};

/// The ledger. It keeps nothing in memory; everything stands in the database.
#[derive(Clone)]
pub struct Ledger {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    configuration: Arc<dyn Configuration>,
    outbox: Arc<dyn Outbox>,
}

impl Ledger {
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
        }
    }

    pub(crate) fn settings(&self) -> Arc<Settings> {
        self.configuration.current()
    }

    pub(crate) async fn tell(&self, tx: &mut Tx<'_>, event: impl Into<Event>) -> Result<(), Fault> {
        Ok(self.outbox.write(tx, event.into()).await?)
    }

    /// Locks accounts in the fixed order. Every function that changes money does this first.
    pub(crate) async fn lock_rows(&self, tx: &mut Tx<'_>, accounts: &[RowId]) -> Result<(), Fault> {
        tx.lock::<LockAccounts>(accounts).await?;
        Ok(())
    }
}
