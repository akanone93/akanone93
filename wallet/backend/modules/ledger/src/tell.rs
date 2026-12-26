// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of the ledger in the outbox of its schema.

use kit_db::{DbError, Tx, Work};

use crate::{LedgerEvent, Outbox};

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "ledger"
);

// No register names a subscriber of these events.
kit_events::published!(LedgerEvent: source = "ledger", module = Storage, subscribers = []);

/// What an event is about.
fn subject(event: &LedgerEvent) -> String {
    match event {
        LedgerEvent::JournalPosted(e) => e.journal_id.to_string(),
        LedgerEvent::HoldExpired(e) => e.hold_id.to_string(),
        LedgerEvent::HoldOverdue(e) => e.hold_id.to_string(),
        LedgerEvent::AccountStatusChanged(e) => e.account_id.to_string(),
        LedgerEvent::DayOpened(e) => e.business_date.to_string(),
        LedgerEvent::DayClosed(e) => e.business_date.to_string(),
        LedgerEvent::ProofSucceeded(e) => format!("proof:{}", e.number),
        LedgerEvent::ProofFailed(e) => format!("proof:{}", e.number),
        LedgerEvent::BlockSealed(e) => format!("block:{}", e.block_no),
    }
}

/// Writes each event in the transaction of the change that it tells.
pub struct EventOutbox;

impl Outbox for EventOutbox {
    fn write<'t>(&'t self, tx: &'t mut Tx<'_>, event: LedgerEvent) -> Work<'t, (), DbError> {
        Box::pin(async move {
            kit_events::write(tx, subject(&event), &event).await?;
            Ok(())
        })
    }
}
