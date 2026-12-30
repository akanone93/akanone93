// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of the module, written in the transaction of their change.

use core::fmt::Display;

use kit_db::Tx;

use crate::ConnectorEvent;
use crate::fault::Fault;

kit_events::published!(ConnectorEvent: source = "connectors", module = crate::Storage, subscribers = []);

pub(crate) async fn tell(
    tx: &mut Tx<'_>,
    subject: impl Display,
    event: &ConnectorEvent,
) -> Result<(), Fault> {
    kit_events::write(tx, subject, event).await?;
    Ok(())
}
