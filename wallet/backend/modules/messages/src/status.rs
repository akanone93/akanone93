// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What staff see of deliveries: states, never a text or a value.

use kit_contract::Code;
use kit_db::{At, Context, RowId};
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::inbox::{cursor, message_id, next_page};
use crate::queries::{Status, StatusDeliveries, StatusDelivery};
use crate::{
    GetStatusRequest, GetStatusResponse, MessageChannel, MessageDelivery, MessageDeliveryState,
    MessageModule, MessageState, MessageStatus, MessageTopic,
};

fn delivery(row: &StatusDelivery) -> Result<MessageDelivery, Fault> {
    let (_, channel, number, provider, reference, state, reason, handed, delivered) = row;
    let damaged = || Fault::Damaged("delivery");
    let code = |text: &Option<String>| text.as_deref().and_then(|t| Code::parse(t).ok());
    Ok(MessageDelivery {
        channel: MessageChannel::of(channel).ok_or_else(damaged)?,
        attempt: number.unsigned_abs(),
        provider: code(provider),
        provider_ref: code(reference),
        state: MessageDeliveryState::of(state).ok_or_else(damaged)?,
        reason: code(reason),
        parts: None,
        cost: None,
        handed_over_at: handed.as_ref().map(|At(at)| *at),
        delivered_at: delivered.as_ref().map(|At(at)| *at),
    })
}

impl MessageModule {
    pub(crate) async fn status(
        &self,
        ctx: &mut Context,
        request: &GetStatusRequest,
    ) -> Result<GetStatusResponse, Fault> {
        if request.party_id.is_none() && request.message_id.is_none() {
            return Err(Fault::General(GeneralError::InvalidRequest {
                field: "party_id",
            }));
        }
        let party = request.party_id.map(|id| RowId::new(id.to_bytes()));
        let message = request.message_id.map(|id| RowId::new(id.to_bytes()));
        let size = request.page_size.unwrap_or(30).clamp(1, 100);
        let below = cursor(request.page_token.as_ref())?;
        let limit = i64::from(size);
        let (rows, deliveries) = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let rows = tx.all::<Status>((party, message, below, limit)).await?;
                    let ids: Vec<RowId> = rows.iter().map(|row| row.0).collect();
                    let deliveries = tx.all::<StatusDeliveries>((&ids[..],)).await?;
                    Ok::<_, Fault>((rows, deliveries))
                })
            })
            .await?;
        let full = rows.len() == usize::try_from(size).unwrap_or(usize::MAX);
        let last = rows.last().map(|row| row.0).filter(|_| full);
        let mut statuses = Vec::new();
        for (id, party, key, topic, state, read) in rows {
            let damaged = || Fault::Damaged("message");
            let state = if read.is_some() {
                Some(MessageState::Read)
            } else {
                MessageState::of(&state)
            };
            let of_message = deliveries.iter().filter(|row| row.0 == id);
            statuses.push(MessageStatus {
                message_id: message_id(id)?,
                party_id: PartyId::from_bytes(*party.as_bytes()).map_err(|_| damaged())?,
                template_key: Code::parse(&key).map_err(|_| damaged())?,
                topic: MessageTopic::of(&topic).ok_or_else(damaged)?,
                state: state.ok_or_else(damaged)?,
                deliveries: of_message.map(delivery).collect::<Result<_, _>>()?,
            });
        }
        Ok(GetStatusResponse {
            statuses,
            next_page_token: last.map(next_page).transpose()?,
            as_of: self.clock.now(),
        })
    }
}
