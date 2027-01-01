// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of the emergency stop.

use kit_db::Tx;
use kit_ids::PartyId;

use crate::TrustEvent;
use crate::fault::Fault;

kit_events::published!(TrustEvent: source = "trust", module = crate::Storage, subscribers = [
    "risk" => ["trust.fraudReported.v1", "trust.fraudReportDecided.v1"],
    "reporting" => ["trust.fraudReported.v1"],
    "messages" => [
        "trust.emergencyStopSet.v1",
        "trust.stopLiftRequested.v1",
        "trust.emergencyStopLifted.v1",
        "trust.protectionChanged.v1",
        "trust.trustedPersonChanged.v1",
        "trust.fraudReported.v1",
        "trust.fraudReportDecided.v1",
        "trust.amountKept.v1",
        "trust.amountReleased.v1",
    ],
]);

/// Writes an event in the transaction of its change.
pub(crate) async fn tell(tx: &mut Tx<'_>, party: PartyId, event: TrustEvent) -> Result<(), Fault> {
    kit_events::write(tx, party, &event).await?;
    Ok(())
}
