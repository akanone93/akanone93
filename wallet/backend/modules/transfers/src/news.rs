// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module takes in from `movement` (`TRF-013`). Each event of a movement of an own
//! quote connects the two in the records that nobody changes. Every step can run again, so a
//! stop anywhere loses nothing: the event is noted only after its work is done.

use kit_db::{Cause, Context};
use kit_events::{Handled, News, receive};
use kit_ids::{MovementId, QuoteId};
use serde_json::Value;

use crate::fault::{Fault, invalid};
use crate::{Outside, Storage, TransferModule, TransferRefusal};

fn read<'a>(data: &'a Value, key: &str) -> Option<&'a str> {
    data.get(key).and_then(Value::as_str)
}

impl<O: Outside> TransferModule<O> {
    /// The consumer of the events of `movement`. Events of other modules, events without a
    /// quote and quotes of others change nothing.
    ///
    /// # Errors
    /// `InvalidRequest` for an event without a readable movement or quote. The database did
    /// not do the work: the event comes again.
    pub async fn movement_news(
        &self,
        ctx: &mut Context,
        news: &News,
    ) -> Result<Handled<()>, TransferRefusal> {
        let (kind, data) = news.content();
        if !kind.starts_with("movement.") {
            return Ok(Handled::Now(()));
        }
        // An incoming payment has no quote.
        if data.get("quoteId").is_none_or(Value::is_null) {
            return Ok(Handled::Now(()));
        }
        let unreadable = || TransferRefusal::from(invalid("event"));
        let quote = read(data, "quoteId").and_then(|text| QuoteId::parse(text).ok());
        let movement = read(data, "movementId").and_then(|text| MovementId::parse(text).ok());
        let (quote, movement) = (
            quote.ok_or_else(unreadable)?,
            movement.ok_or_else(unreadable)?,
        );
        match kind {
            "movement.completed.v1" => self.movement_completed(ctx, quote, movement).await?,
            "movement.failed.v1" | "movement.refused.v1" | "movement.cancelled.v1" => {
                self.movement_failed(ctx, quote, movement).await?;
            }
            "movement.expired.v1" => self.movement_expired(ctx, quote, movement).await?,
            "movement.pending.v1" | "movement.held.v1" | "movement.awaitingApproval.v1" => {
                self.movement_created(ctx, quote, movement).await?;
            }
            _ => return Ok(Handled::Now(())),
        }
        let cause = Cause::operation("transfer.MovementEvent");
        receive(ctx, Storage, news, cause, |_| {
            Box::pin(async { Ok::<_, Fault>(()) })
        })
        .await
        .map_err(TransferRefusal::from)
    }
}
