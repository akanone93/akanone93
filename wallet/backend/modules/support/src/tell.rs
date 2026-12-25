// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of support that the built operations publish.

use kit_db::{RowId, Tx};
use kit_ids::{ComplaintId, ConversationId, PartyId};

use crate::fault::Fault;
use crate::{SupportConversationReplied, SupportEvent};

kit_events::published!(SupportEvent: source = "support", module = crate::Storage, subscribers = []);

/// Staff answered: told in the same transaction as the answer.
pub(crate) async fn replied(
    tx: &mut Tx<'_>,
    conversation: ConversationId,
    party: RowId,
) -> Result<(), Fault> {
    let event = SupportEvent::ConversationReplied(SupportConversationReplied {
        conversation_id: conversation,
        party_id: PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::Damaged("party"))?,
    });
    kit_events::write(tx, conversation, &event).await?;
    Ok(())
}

/// An event of a complaint, in the transaction of its change.
pub(crate) async fn complaint(
    tx: &mut Tx<'_>,
    complaint: ComplaintId,
    event: SupportEvent,
) -> Result<(), Fault> {
    kit_events::write(tx, complaint, &event).await?;
    Ok(())
}
