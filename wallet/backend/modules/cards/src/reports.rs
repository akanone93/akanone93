// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the processor reports about a card (`CRD-016`, `CRD-029`).

use kit_contract::Admitted;
use kit_db::Tx;
use kit_errors::GeneralError;
use serde_json::json;

use crate::life::{lost_or_stolen, tell_blocked};
use crate::module::{CardModule, clean, connector};
use crate::request::end;
use crate::store::{Fault, Once, Row, by_reference, lock, message, save, tell};
use crate::{CardEvent, HandleStateChangeRequest, HandleStateChangeResponse, op};

impl CardModule {
    pub(crate) async fn state_report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::HandleStateChange>,
        request: HandleStateChangeRequest,
    ) -> Result<HandleStateChangeResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        if let Some(first) = once.answered(tx).await? {
            return Ok(first);
        }
        let position: i64 = request
            .position
            .as_str()
            .parse()
            .map_err(|_| GeneralError::InvalidRequest { field: "position" })?;
        let id = by_reference(tx, &connector(admitted), request.card_ref.as_str()).await?;
        let mut row = lock(tx, &id).await?;
        // A repeated or older report changes nothing.
        if position > row.processor_position {
            row.processor_position = position;
            if let Some(tracking) = &request.tracking_ref {
                row.tracking_ref = Some(tracking.as_str().to_owned());
            }
            let reason = request.reason.map_or("issuer", |r| r.code());
            self.adopt(tx, row, request.state.code(), reason).await?;
        }
        once.answer(tx, message(json!({ "accepted": true }))?).await
    }

    /// Takes over a state that restricts more than the own one, and no other.
    async fn adopt(
        &self,
        tx: &mut Tx<'_>,
        mut row: Row,
        state: &str,
        reason: &str,
    ) -> Result<(), Fault> {
        let now = self.now_ms();
        let own = row.state.clone();
        let working = ["active", "frozen", "blocked"].contains(&own.as_str());
        let waiting = ["approved", "producing", "sent"].contains(&own.as_str());
        match state {
            "producing" | "sent" | "returned" => return delivery(tx, row, state, now).await,
            "active" if own == "active" => {}
            "frozen" if own == "frozen" => {}
            // A freeze of the processor is kept as a block of the issuer, which the holder
            // cannot lift.
            "frozen" | "blocked" if own == "active" || own == "frozen" => {
                "blocked".clone_into(&mut row.state);
                row.block_reason = Some(reason.to_owned());
                row.frozen_by = None;
                row = save(tx, &row).await?;
                return tell_blocked(tx, &row, reason).await;
            }
            "blocked" if own == "blocked" => {
                if lost_or_stolen(Some(reason)) && !lost_or_stolen(row.block_reason.as_deref()) {
                    row.block_reason = Some(reason.to_owned());
                }
            }
            "frozen" | "blocked" | "cancelled" | "expired" if waiting => {
                return end(tx, &mut row, "cancelled", "processor", now).await;
            }
            "cancelled" if working => {
                return end(tx, &mut row, "cancelled", "processor", now).await;
            }
            "expired" if working => return end(tx, &mut row, "expired", "processor", now).await,
            "cancelled" | "expired" => {}
            _ => {
                // Less than what is known here: nothing changes, somebody looks at it, and
                // the processor is told again.
                self.parts.alerts.raise("card.processorState", &row.id);
                row.state_unsent = row.processor_ref.is_some() && !waiting;
            }
        }
        save(tx, &row).await?;
        Ok(())
    }
}

/// Production and dispatch; a report that goes back changes only the tracking.
async fn delivery(tx: &mut Tx<'_>, mut row: Row, state: &str, now: i64) -> Result<(), Fault> {
    if row.form == "physical" {
        if row.state == "approved" && row.processor_ref.is_some() && state != "returned" {
            "producing".clone_into(&mut row.state);
            row = save(tx, &row).await?;
        }
        if row.state == "producing" && state == "sent" {
            "sent".clone_into(&mut row.state);
            row.sent_ms = Some(now);
        }
    }
    let changed = row.tracking_state.as_deref() != Some(state);
    row.tracking_state = Some(state.to_owned());
    let row = save(tx, &row).await?;
    if changed {
        let data = json!({ "cardId": row.id, "trackingState": state });
        tell(tx, &row.id, CardEvent::DeliveryChanged, data).await?;
    }
    Ok(())
}
