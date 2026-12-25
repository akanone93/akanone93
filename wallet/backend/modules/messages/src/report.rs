// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reports of providers and of the app.

use kit_contract::Admitted;
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::MessageId;

use crate::deliver::CHANNELS;
use crate::fault::Fault;
use crate::queries::{Receipt, Shown};
use crate::{
    MessageChannel, MessageDeliveryState, MessageModule, ReportDeliveryRequest,
    ReportDeliveryResponse, ReportShownRequest, ReportShownResponse, op, tell,
};

impl MessageModule {
    pub(crate) async fn shown(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReportShown>,
        request: &ReportShownRequest,
    ) -> Result<ReportShownResponse, Fault> {
        let not_found = || Fault::General(GeneralError::NotFound);
        let party = admitted.principal().party().ok_or_else(not_found)?;
        let id = RowId::new(request.message_id.to_bytes());
        let done = tx
            .optional::<Shown>((id, RowId::new(party.to_bytes())))
            .await?;
        let word = done.and_then(|(word,)| word).ok_or_else(not_found)?;
        tell::ended(tx, request.message_id, MessageChannel::Push, &word).await?;
        Ok(ReportShownResponse {})
    }

    /// A connector reports on its own deliveries only; a report of anything else is answered
    /// like any other and changes nothing.
    pub(crate) async fn receipt(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReportDelivery>,
        request: &ReportDeliveryRequest,
    ) -> Result<ReportDeliveryResponse, Fault> {
        let delivered = match request.state {
            MessageDeliveryState::Delivered => true,
            MessageDeliveryState::Failed | MessageDeliveryState::Expired => false,
            _ => return Ok(ReportDeliveryResponse {}),
        };
        if admitted.principal().name() != request.provider.as_str() {
            return Ok(ReportDeliveryResponse {});
        }
        let timing = self.book.timing();
        let pause = i64::try_from(timing.retry_pause.as_secs()).unwrap_or(i64::MAX);
        let tries = i32::try_from(timing.tries.max(1)).unwrap_or(i32::MAX);
        let providers = CHANNELS.map(|c| i32::try_from(self.of(c).len()).unwrap_or(0));
        let params = (
            request.provider.as_str(),
            request.provider_ref.as_str(),
            delivered,
            pause,
            tries,
            &providers[..],
        );
        if let Some((id, channel, word)) = tx.optional::<Receipt>(params).await? {
            let message = MessageId::from_bytes(*id.as_bytes());
            let message = message.map_err(|_| Fault::Damaged("id"))?;
            let channel = CHANNELS.into_iter().find(|c| c.code() == channel);
            let channel = channel.ok_or(Fault::Damaged("channel"))?;
            tell::ended(tx, message, channel, &word).await?;
            self.watch_campaign(tx, id).await?;
        }
        Ok(ReportDeliveryResponse {})
    }
}
