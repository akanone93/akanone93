// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the ledger needs from outside: its settings and a place for its events.

use std::sync::Arc;

use kit_db::{DbError, Tx, Work};
use kit_ids::{HoldId, Instant, MovementId};
use kit_money::Money;

use crate::{LedgerEvent, Settings};

/// Gives the settings that count at this moment. They can change while the program runs.
pub trait Configuration: Send + Sync {
    /// The present settings.
    fn current(&self) -> Arc<Settings>;
}

impl Configuration for Arc<Settings> {
    fn current(&self) -> Arc<Settings> {
        Self::clone(self)
    }
}

/// Takes the events of the ledger in the transaction of the change that they tell about, so
/// that either both exist or neither.
pub trait Outbox: Send + Sync {
    /// Writes an event down for delivery.
    fn write<'t>(&'t self, tx: &'t mut Tx<'_>, event: Event) -> Work<'t, (), DbError>;
}

/// An event of the ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// One that the interface declares.
    Declared(LedgerEvent),
    /// `ledger.holdOverdue`: a hold that waits for a decision has passed its expiry time.
    HoldOverdue(HoldOverdue),
}

impl From<LedgerEvent> for Event {
    fn from(event: LedgerEvent) -> Self {
        Self::Declared(event)
    }
}

/// The content of `ledger.holdOverdue`. It is sent once for each expiry time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldOverdue {
    /// The hold.
    pub hold_id: HoldId,
    /// The movement of the hold.
    pub movement_id: MovementId,
    /// What is still held.
    pub held: Money,
    /// The expiry time that has passed.
    pub expires_at: Instant,
}
