// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of the module in closing a customer (`CRD-077`).

use core::time::Duration;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation, ObligationKind, op,
};
use kit_contract::{Admitted, DbStore, Halt, NoError, Refusal};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::PartyId;
use serde_json::json;

use crate::CardError;
use crate::cash::{lock_order, save_order, tell_ended};
use crate::module::{CardModule, transaction};
use crate::queries::{HolderCards, Obligations, OpenCash};
use crate::request::end;
use crate::store::{Fault, Row, lock, message};

fn obligation(kind: ObligationKind, card: Option<&str>, action: &str) -> Result<Obligation, Fault> {
    let kind = match kind {
        ObligationKind::Card => "OBLIGATION_KIND_CARD",
        ObligationKind::Balance => "OBLIGATION_KIND_BALANCE",
        ObligationKind::Loan => "OBLIGATION_KIND_LOAN",
        ObligationKind::PendingPayment => "OBLIGATION_KIND_PENDING_PAYMENT",
        _ => "OBLIGATION_KIND_OTHER",
    };
    message(json!({ "kind": kind, "reference": card, "action": action }))
}

impl CardModule {
    /// Everything that must be settled before this customer can leave.
    ///
    /// # Errors
    /// `ProcessorUnavailable` where the database does not answer.
    pub async fn obligations(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<Obligation>, CardError> {
        self.owed(ctx, party)
            .await
            .map_err(|_| CardError::ProcessorUnavailable)
    }

    async fn owed(&self, ctx: &mut Context, party: PartyId) -> Result<Vec<Obligation>, Fault> {
        let holder = party.to_string();
        let (cards, open) = transaction(&self.boundaries, ctx, "card.ListObligations", move |tx| {
            let holder = holder.clone();
            Box::pin(async move {
                let cards = tx.all::<HolderCards>((&holder,)).await?;
                Ok((cards, tx.all::<Obligations>((&holder,)).await?))
            })
        })
        .await?;
        let mut all = Vec::new();
        for (text,) in cards {
            let row = Row::read(&text)?;
            all.push(obligation(
                ObligationKind::Card,
                Some(&row.id),
                "cancel_card",
            )?);
        }
        for (what, card) in open {
            let (kind, action) = match what.as_str() {
                "hold" => (ObligationKind::PendingPayment, "wait_for_clearing"),
                "debt" => (ObligationKind::Balance, "pay_debt"),
                "cash" => (ObligationKind::PendingPayment, "wait_for_cash"),
                _ => (ObligationKind::Other, "wait_for_dispute"),
            };
            all.push(obligation(kind, Some(&card), action)?);
        }
        match self.parts.money.credit_used(party).await {
            Some(0) => {}
            Some(_) => all.push(obligation(ObligationKind::Loan, None, "repay_credit")?),
            // Unknown stays unknown, and holds the closing.
            None => all.push(obligation(ObligationKind::Loan, None, "check_credit")?),
        }
        Ok(all)
    }

    /// Cancels every card and removes every token. May be asked for again.
    ///
    /// # Errors
    /// `ProcessorUnavailable` where the database does not answer.
    pub async fn close(&self, ctx: &mut Context, party: PartyId) -> Result<(), CardError> {
        let (holder, now) = (party.to_string(), self.now_ms());
        transaction(&self.boundaries, ctx, "card.Close", move |tx| {
            let holder = holder.clone();
            Box::pin(async move {
                for (text,) in tx.all::<HolderCards>((&holder,)).await? {
                    let mut row = lock(tx, &Row::read(&text)?.id).await?;
                    if !row.is_final() {
                        end(tx, &mut row, "cancelled", "closing", now).await?;
                    }
                }
                if let Some((id,)) = tx.optional::<OpenCash>((&holder,)).await? {
                    let mut order = lock_order(tx, &id).await?;
                    if ["quoted", "ready"].contains(&order.state.as_str()) {
                        order.end("cancelled", now);
                        save_order(tx, &order).await?;
                        tell_ended(tx, &order, "cancelled").await?;
                    }
                }
                Ok(())
            })
        })
        .await
        .map_err(|_: Fault| CardError::ProcessorUnavailable)?;
        self.remove_tokens_of(ctx, party).await
    }
}

impl ClosureParticipant for CardModule {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let obligations = self.obligations(ctx, request.party_id).await;
        Ok(ListObligationsResponse {
            obligations: obligations.map_err(|_| again())?,
        })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        // The function of the module has the same name and is the one that is called.
        let ended = Self::close(self, ctx, request.party_id).await;
        ended.map_err(|_| again())?;
        Ok(CloseResponse {})
    }
}

/// Nothing is ended yet, or nobody knows: who closes asks again.
fn again() -> Refusal<NoError> {
    let after = Duration::from_secs(60);
    Refusal::from(GeneralError::DependencyUnavailable { after })
}
