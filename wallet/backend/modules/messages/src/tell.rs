// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of the module, written with the change that they tell.

use kit_contract::Code;
use kit_db::Tx;
use kit_ids::{MessageId, PartyId};

use crate::fault::Fault;
use crate::{
    MessageChannel, MessageDelivered, MessageEvent, MessageFailed, MessageSent, MessageTopic,
};

kit_events::published!(MessageEvent: source = "messages", module = crate::Storage, subscribers = []);

async fn write(tx: &mut Tx<'_>, id: MessageId, event: MessageEvent) -> Result<(), Fault> {
    kit_events::write(tx, id, &event).await?;
    Ok(())
}

pub(crate) async fn sent(
    tx: &mut Tx<'_>,
    message_id: MessageId,
    party_id: PartyId,
    template_key: Code,
    (topic, channel): (MessageTopic, MessageChannel),
) -> Result<(), Fault> {
    let event = MessageEvent::Sent(MessageSent {
        message_id,
        party_id,
        template_key,
        topic,
        channel,
    });
    write(tx, message_id, event).await
}

pub(crate) async fn failed(
    tx: &mut Tx<'_>,
    message_id: MessageId,
    reason: &str,
) -> Result<(), Fault> {
    let reason_code = Code::parse(reason).map_err(|_| Fault::Damaged("reason"))?;
    let event = MessageEvent::Failed(MessageFailed {
        message_id,
        reason_code,
    });
    write(tx, message_id, event).await
}

/// What `message.settle` named.
pub(crate) async fn ended(
    tx: &mut Tx<'_>,
    message_id: MessageId,
    channel: MessageChannel,
    word: &str,
) -> Result<(), Fault> {
    match word {
        "delivered" => {
            let event = MessageEvent::Delivered(MessageDelivered {
                message_id,
                channel,
            });
            write(tx, message_id, event).await
        }
        "failed" => failed(tx, message_id, "all_channels").await,
        _ => Ok(()),
    }
}
