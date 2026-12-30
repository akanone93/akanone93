// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of the module in closing a customer (`CRD-077`).

use kit_contract::shared::closure::{Obligation, ObligationKind};
use kit_db::Context;
use kit_ids::PartyId;
use serde_json::json;

use crate::CardError;
use crate::module::{CardModule, transaction};
use crate::queries::{HolderCards, Obligations};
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
                Ok(())
            })
        })
        .await
        .map_err(|_: Fault| CardError::ProcessorUnavailable)?;
        self.remove_tokens_of(ctx, party).await
    }
}
