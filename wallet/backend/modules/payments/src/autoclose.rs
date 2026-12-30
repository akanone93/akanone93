// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands in the way of closing a party, and what ends with it.

use crate::PaymentError;
use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::ports::Outside;
use crate::queries::{BlockAllPayees, Obligations, PutMode, RemoveAllSaved, StopParty};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

/// A thing that stands between a party and its closing (PMT-049).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PaymentObligation {
    /// The purchase.
    pub purchase_id: String,
    /// `payment_open` or `token_missing`.
    pub kind: String,
}
impl<O: Outside> PaymentModule<O> {
    /// What stands between the party and its closing: payments that are not final and
    /// prepaid purchases whose token is missing (PMT-049).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn obligations(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<PaymentObligation>, kit_contract::Refusal<PaymentError>> {
        let party = party.to_string();
        let party = party.as_str();
        let most = i64::from(self.rules().saved_list_max);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Obligations>((party, most)).await?) })
            })
            .await?;
        Ok(rows
            .into_iter()
            .map(|(purchase_id, kind)| PaymentObligation { purchase_id, kind })
            .collect())
    }

    /// The closing of a party: ends reminders and automatic payments and removes the saved
    /// billers (PMT-049). Direct debits are switched off, every payee is blocked and the
    /// mandates are ended (PMT-083).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn close_party(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), kit_contract::Refusal<PaymentError>> {
        let party = party.to_string();
        let party = party.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "payment.Close",
            "close_party",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("payment.Close"), |tx| {
            Box::pin(async move {
                tx.run::<StopParty>((party, true)).await?;
                tx.run::<RemoveAllSaved>((party,)).await?;
                tx.run::<PutMode>((party, "off", None)).await?;
                tx.run::<BlockAllPayees>((party,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.tell_ended(ctx, 100).await?;
        Ok(())
    }
}
