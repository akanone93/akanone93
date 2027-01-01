// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of the wallets in the outbox of their schema.

use kit_db::{DbError, Tx, Work};

use crate::{Outbox, WalletEvent};

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "wallet"
);

// No register names a subscriber of these events.
kit_events::published!(WalletEvent: source = "wallets", module = Storage, subscribers = [
    "messages" => [
        "wallet.opened.v1",
        "wallet.statusChanged.v1",
        "wallet.closed.v1",
        "wallet.dormancyNear.v1",
        "wallet.becameDormant.v1",
    ],
]);

/// Writes each event in the transaction of the change that it tells.
pub struct EventOutbox;

impl Outbox for EventOutbox {
    fn write<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        wallet: String,
        event: WalletEvent,
    ) -> Work<'t, (), DbError> {
        Box::pin(async move {
            kit_events::write(tx, wallet, &event).await?;
            Ok(())
        })
    }
}
