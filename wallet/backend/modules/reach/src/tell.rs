// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of reach (reach.md §7). An event is written with its change and names no more
//! than the ID of the person.

use kit_db::Tx;

use crate::ReachEvent;
use crate::fault::Fault;

kit_events::published!(ReachEvent: source = "reach", module = crate::Storage,
    subscribers = [
    "messages" => ["reach.windowChanged.v1"],
]);

/// Writes the event into the transaction of its change.
pub(crate) async fn tell(tx: &mut Tx<'_>, subject: &str, event: ReachEvent) -> Result<(), Fault> {
    kit_events::write(tx, subject.to_owned(), &event).await?;
    Ok(())
}
