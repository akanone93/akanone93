// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of the emergency stop.

use kit_db::Tx;
use kit_ids::PartyId;

use crate::TrustEvent;
use crate::fault::Fault;

kit_events::published!(TrustEvent: source = "trust", module = crate::Storage, subscribers = [
    "risk" => ["trust.fraudReported.v1", "trust.fraudReportDecided.v1"],
]);

/// Writes an event in the transaction of its change.
pub(crate) async fn tell(tx: &mut Tx<'_>, party: PartyId, event: TrustEvent) -> Result<(), Fault> {
    kit_events::write(tx, party, &event).await?;
    Ok(())
}
