// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of a movement, written in the transaction of the change that they tell about.

use kit_db::Tx;

use crate::engine::Fault;
use crate::quote::code;
use crate::stored::Stored;
use crate::{MovementCompleted, MovementEvent, MovementRefused, MovementState};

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
            channel: code("app")?,
            structured_reference: None,
            amount: movement.amount,
            received: movement.received,
            total,
            source_party_id: Some(stored.party),
            destination_party_id: Some(stored.destination_party),
            charges: movement.charges.clone(),
            route: None,
            parent_id: None,
            relation: None,
            shortfall: None,
        }),
        MovementState::Refused => MovementEvent::Refused(MovementRefused {
            movement_id: movement.movement_id,
            quote_id: movement.quote_id,
            movement_type: movement.movement_type.clone(),
            state: movement.state,
            channel: code("app")?,
            structured_reference: None,
            amount: movement.amount,
            reason: movement.reason.clone().ok_or(Fault::Damaged("reason"))?,
        }),
        _ => return Err(Fault::Damaged("state")),
    };
    kit_events::write(tx, movement.movement_id, &event).await?;
    Ok(())
}
