// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `message.SendAgain`: the same message once more, as a new delivery of it.

use kit_contract::{Admitted, Declared};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::ports::Standing;
use crate::queries::{CountResends, FindResend, InsertResend, LockMessage};
use crate::{
    MessageChannel, MessageDelivery, MessageDeliveryState, MessageError, MessageModule,
    MessageTopic, SendAgainRequest, SendAgainResponse, op,
};

fn answer(channel: MessageChannel, number: i32) -> SendAgainResponse {
    SendAgainResponse {
        delivery: MessageDelivery {
            channel,
            attempt: number.unsigned_abs(),
            provider: None,
            provider_ref: None,
            state: MessageDeliveryState::Queued,
            reason: None,
            parts: None,
            cost: None,
            handed_over_at: None,
            delivered_at: None,
        },
    }
}

fn channel(word: &str) -> Result<MessageChannel, Fault> {
    match word {
        "sms" => Ok(MessageChannel::Sms),
        "email" => Ok(MessageChannel::Email),
        _ => Err(Fault::Damaged("channel")),
    }
}

impl MessageModule {
    pub(crate) async fn again(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SendAgain>,
        request: &SendAgainRequest,
    ) -> Result<SendAgainResponse, Fault> {
        let key = admitted
            .key()
            .ok_or(Fault::General(GeneralError::KeyReused))?;
        let caller = admitted.principal().name();
        let key = format!("{}:{caller}:{key}", op::SendAgain::OPERATION.name);
        let id = RowId::new(request.message_id.to_bytes());
        let found = tx.lock::<LockMessage>(&[id]).await?;
        let (party, topic, _) = found
            .into_iter()
            .next()
            .ok_or(Fault::General(GeneralError::NotFound))?;
        if let Some((other, word, number)) = tx.optional::<FindResend>((&key,)).await? {
            if other != id {
                return Err(Fault::General(GeneralError::KeyReused));
            }
            return Ok(answer(channel(&word)?, number));
        }
        let party = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::Damaged("party"))?;
        // A read of another module inside the transaction is bounded by its own deadline.
        let reach = self
            .people
            .reach(party)
            .await
            .ok_or(MessageError::NoChannel)?;
        let timing = self.book.timing();
        let (count,) = tx
            .optional::<CountResends>((id,))
            .await?
            .ok_or(Fault::Damaged("count"))?;
        if topic == MessageTopic::Offers.code()
            || reach.standing != Standing::Active
            || count >= i64::from(timing.resend_limit)
        {
            return Err(MessageError::NotSentAgain.into());
        }
        let by = if reach.sms {
            MessageChannel::Sms
        } else if reach.email {
            MessageChannel::Email
        } else {
            return Err(MessageError::NoChannel.into());
        };
        let expiry = i64::try_from(timing.expiry_service.as_secs()).unwrap_or(i64::MAX);
        let (number,) = tx
            .optional::<InsertResend>((id, by.code(), &key, expiry))
            .await?
            .ok_or(Fault::Damaged("delivery"))?;
        Ok(answer(by, number))
    }
}
