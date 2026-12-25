// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of a movement, written in the transaction of the change that they tell about.

use kit_contract::EntityRef;
use kit_db::Tx;
use kit_ids::Instant;

use crate::engine::Fault;
use crate::quote::code;
use crate::stored::Stored;
use crate::{
    MovementAwaitingApproval, MovementCancelled, MovementCompleted, MovementEvent, MovementExpired,
    MovementFailed, MovementOutcome, MovementPending, MovementRefused, MovementState,
};

kit_events::published!(MovementEvent: source = "movement", module = crate::Storage, subscribers = []);

/// Writes `movement.completed` or `movement.refused` for the movement as it now stands.
pub(crate) async fn publish(tx: &mut Tx<'_>, stored: &Stored) -> Result<(), Fault> {
    let movement = &stored.movement;
    let total = movement.total.ok_or(Fault::Damaged("total"))?;
    let event = match movement.state {
        MovementState::Completed => MovementEvent::Completed(MovementCompleted {
            movement_id: movement.movement_id,
            quote_id: movement.quote_id,
            movement_type: movement.movement_type.clone(),
            state: movement.state,
            channel: movement.initiator.channel.clone(),
            structured_reference: None,
            amount: movement.amount,
            received: movement.received,
            total,
            source_party_id: Some(stored.party),
            destination_party_id: Some(stored.destination_party),
            charges: movement.charges.clone(),
            route: movement.route.clone(),
            parent_id: None,
            relation: None,
            shortfall: None,
        }),
        MovementState::Refused => MovementEvent::Refused(MovementRefused {
            movement_id: movement.movement_id,
            quote_id: movement.quote_id,
            movement_type: movement.movement_type.clone(),
            state: movement.state,
            channel: movement.initiator.channel.clone(),
            structured_reference: None,
            amount: movement.amount,
            reason: movement.reason.clone().ok_or(Fault::Damaged("reason"))?,
        }),
        MovementState::Failed => MovementEvent::Failed(MovementFailed {
            movement_id: movement.movement_id,
            quote_id: movement.quote_id,
            movement_type: movement.movement_type.clone(),
            state: movement.state,
            channel: movement.initiator.channel.clone(),
            structured_reference: None,
            amount: movement.amount,
            reason: movement.reason.clone().ok_or(Fault::Damaged("reason"))?,
        }),
        MovementState::Pending => MovementEvent::Pending(MovementPending {
            movement_id: movement.movement_id,
            quote_id: movement.quote_id,
            movement_type: movement.movement_type.clone(),
            state: movement.state,
            channel: movement.initiator.channel.clone(),
            structured_reference: None,
            route: movement.route.clone(),
            expected_at: movement.deadline_at,
            unknown: movement.outcome == MovementOutcome::Unknown,
        }),
        _ => return Err(Fault::Damaged("state")),
    };
    kit_events::write(tx, movement.movement_id, &event).await?;
    Ok(())
}

/// Writes `movement.awaitingApproval`: who may approve, under which rule, and until when.
pub(crate) async fn publish_waiting(
    tx: &mut Tx<'_>,
    stored: &Stored,
    rule: &str,
    until_ms: i64,
) -> Result<(), Fault> {
    let movement = &stored.movement;
    let event = MovementEvent::AwaitingApproval(MovementAwaitingApproval {
        movement_id: movement.movement_id,
        quote_id: movement.quote_id,
        movement_type: movement.movement_type.clone(),
        state: movement.state,
        channel: movement.initiator.channel.clone(),
        structured_reference: None,
        amount: movement.amount,
        approver: code(rule)?,
        approver_id: None,
        deadline_at: Instant::from_unix_millis(until_ms).map_err(|_| Fault::Damaged("instant"))?,
    });
    kit_events::write(tx, movement.movement_id, &event).await?;
    Ok(())
}

/// Writes `movement.cancelled` with who declined, or `movement.expired`.
pub(crate) async fn publish_ended(
    tx: &mut Tx<'_>,
    stored: &Stored,
    by: Option<EntityRef>,
) -> Result<(), Fault> {
    let movement = &stored.movement;
    let channel = movement.initiator.channel.clone();
    let event = match (movement.state, by) {
        (MovementState::Cancelled, Some(by)) => MovementEvent::Cancelled(MovementCancelled {
            movement_id: movement.movement_id,
            quote_id: movement.quote_id,
            movement_type: movement.movement_type.clone(),
            state: movement.state,
            channel,
            structured_reference: None,
            amount: movement.amount,
            ended_by: by,
        }),
        (MovementState::Expired, None) => MovementEvent::Expired(MovementExpired {
            movement_id: movement.movement_id,
            quote_id: movement.quote_id,
            movement_type: movement.movement_type.clone(),
            state: movement.state,
            channel,
            structured_reference: None,
            amount: movement.amount,
            waited_for: None,
        }),
        _ => return Err(Fault::Damaged("state")),
    };
    kit_events::write(tx, movement.movement_id, &event).await?;
    Ok(())
}
