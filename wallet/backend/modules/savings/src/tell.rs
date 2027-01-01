// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events, written in the transaction of their change.

use core::fmt::Display;

use kit_db::Tx;

pub(crate) use crate::SavingsEvent;
use crate::fault::Fault;

kit_events::published!(SavingsEvent: source = "savings", module = crate::Storage, subscribers = [
    "messages" => [
        "savings.groupInvited.v1",
        "savings.groupChanged.v1",
        "savings.groupContributionDue.v1",
        "savings.groupContributionMissed.v1",
    ],
]);

pub(crate) async fn tell(
    tx: &mut Tx<'_>,
    subject: impl Display + Send,
    event: SavingsEvent,
) -> Result<(), Fault> {
    kit_events::write(tx, subject, &event)
        .await
        .map_err(|_| Fault::Db)?;
    Ok(())
}
