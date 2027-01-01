// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands in the way of closing a party, and what ends with it.

use core::time::Duration;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation, ObligationKind, op,
};
use kit_contract::{Admitted, Code, DbStore, EntityRef, Halt, NoError, Refusal};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::PaymentError;
use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::ports::Outside;
use crate::queries::{BlockAllPayees, Obligations, PutMode, RemoveAllSaved, StopParty};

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
                crate::program::end_programs(tx, party, None).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.tell_ended(ctx, 100).await?;
        Ok(())
    }
}

/// A purchase that keeps its buyer. What a kind is called that this program does not know is
/// told as a payment that is open: it holds the closing as well.
fn obligation(found: &PaymentObligation) -> Option<Obligation> {
    let action = if found.kind == "token_missing" {
        "await_token"
    } else {
        "await_payment"
    };
    Some(Obligation {
        kind: ObligationKind::PendingPayment,
        // The number of a purchase is no ID that another module can look up.
        reference: EntityRef::parse(&found.purchase_id).ok(),
        action: Code::parse(action).ok()?,
    })
}

impl<O: Outside> ClosureParticipant for PaymentModule<O> {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let found = self.obligations(ctx, request.party_id).await;
        let found = found.map_err(|_| again())?;
        let obligations = found.iter().map(obligation).collect::<Option<_>>();
        Ok(ListObligationsResponse {
            obligations: obligations.ok_or_else(again)?,
        })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let ended = self.close_party(ctx, request.party_id).await;
        ended.map_err(|_| again())?;
        Ok(CloseResponse {})
    }
}

/// Nothing is ended yet, or nobody knows: who closes asks again.
fn again() -> Refusal<NoError> {
    let after = Duration::from_secs(60);
    Refusal::from(GeneralError::DependencyUnavailable { after })
}
