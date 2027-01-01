// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of pricing and limits in the outbox of their schema.

use kit_db::Tx;

use crate::PricingEvent;
use crate::module::{Outbox, Work};

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "pricing"
);

// No register names a subscriber of these events.
kit_events::published!(PricingEvent: source = "pricing-limits", module = Storage, subscribers = [
    "messages" => [
        "pricing.ownLimitChanged.v1",
    ],
]);

/// Writes each event in the transaction of the change that it tells.
pub struct EventOutbox;

impl Outbox for EventOutbox {
    fn write<'t>(&'t self, tx: &'t mut Tx<'_>, subject: String, event: PricingEvent) -> Work<'t> {
        Box::pin(async move {
            kit_events::write(tx, subject, &event).await?;
            Ok(())
        })
    }
}
