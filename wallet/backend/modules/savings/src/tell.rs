// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events, written in the transaction of their change.

use core::fmt::Display;

use kit_db::{Context, RowId, Tx};
use kit_ids::PartyId;

pub(crate) use crate::SavingsEvent;
use crate::common::id;
use crate::fault::Fault;
use crate::queries::Whose;

kit_events::published!(SavingsEvent: source = "savings", module = crate::Storage, subscribers = [
    "messages" => [
        "savings.groupInvited.v1",
        "savings.groupChanged.v1",
        "savings.groupContributionDue.v1",
        "savings.groupContributionMissed.v1",
        "savings.goalReached.v1",
        "savings.ruleSkipped.v1",
        "savings.rulePaused.v1",
        "savings.exitRequested.v1",
        "savings.interestPosted.v1",
        "savings.depositOpened.v1",
        "savings.depositMaturing.v1",
        "savings.depositMatured.v1",
        "savings.depositClosed.v1",
        "savings.groupVoteOpened.v1",
        "savings.groupWithdrawalRequested.v1",
        "savings.groupPayoutDecided.v1",
        "savings.policyBought.v1",
        "savings.policyChanged.v1",
        "savings.premiumFailed.v1",
        "savings.claimChanged.v1",
    ],
]);

fn read(found: &[(String,)]) -> Result<Vec<PartyId>, Fault> {
    found.iter().map(|(party,)| id!(PartyId, party)).collect()
}

/// Who is told of a goal, a deposit, a policy, a claim or a group: its owner and the guardian
/// who manages it, or the members.
pub(crate) async fn whose(tx: &mut Tx<'_>, subject: RowId) -> Result<Vec<PartyId>, Fault> {
    read(&tx.all::<Whose>((subject,)).await?)
}

/// The same outside a transaction.
pub(crate) async fn whose_now(ctx: &mut Context, subject: RowId) -> Result<Vec<PartyId>, Fault> {
    let found = ctx
        .read_boxed(|rx| Box::pin(async move { rx.all::<Whose>((subject,)).await }))
        .await?;
    read(&found)
}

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
