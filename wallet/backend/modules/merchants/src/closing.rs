// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of the module in closing a customer (MER-087).

use core::time::Duration;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation, ObligationKind, op,
};
use kit_contract::{Admitted, Code, DbStore, EntityRef, Halt, NoError, Refusal};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::core::{Work, parse, text};
use crate::fault::{DAMAGED, Fault};
use crate::ports::{Answer, Unanswered};
use crate::queries::Ties;
use crate::{MerchantModule, Outside};

/// The one obligation that closing itself ends.
const WORK: &str = "leave_shop";

impl<O: Outside> MerchantModule<O> {
    /// Everything that must be settled before this party can leave.
    ///
    /// # Errors
    /// Where an answer does not come.
    pub async fn obligations(&self, ctx: &mut Context, party: PartyId) -> Answer<Vec<Obligation>> {
        self.owed(ctx, party).await.map_err(|_| Unanswered)
    }

    async fn owed(&self, ctx: &mut Context, party: PartyId) -> Result<Vec<Obligation>, Fault> {
        let party = &*party.to_string();
        let (ties,) = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Ties>((party,)).await?) })
            })
            .await?
            .ok_or(DAMAGED)?;
        let ties = parse(&ties)?;
        let mut all = Vec::new();
        for tie in ties.as_array().ok_or(DAMAGED)? {
            let own = tie.get("own").and_then(Value::as_bool).ok_or(DAMAGED)?;
            let action = if own { "close_merchant" } else { WORK };
            all.push(Obligation {
                kind: ObligationKind::Other,
                reference: Some(EntityRef::parse(text(tie, "id")?).map_err(|_| DAMAGED)?),
                action: Code::parse(action).map_err(|_| DAMAGED)?,
            });
        }
        Ok(all)
    }

    /// At closing: ends the work of the person in every shop. Says no, and changes nothing, while
    /// the person still has a merchant.
    ///
    /// # Errors
    /// Where an answer does not come; the closing is repeated.
    pub async fn close_party(&self, ctx: &mut Context, party: PartyId) -> Answer<bool> {
        self.leave(ctx, party).await.map_err(|_| Unanswered)
    }

    async fn leave(&self, ctx: &mut Context, party: PartyId) -> Result<bool, Fault> {
        let open = self.owed(ctx, party).await?;
        if open.iter().any(|o| o.action.as_str() != WORK) {
            return Ok(false);
        }
        let work = Work {
            name: "person_left",
            who: &self.itself(),
            request: &json!({"partyId": party.to_string()}),
            given: &Value::Null,
        };
        self.note(ctx, "merchants.CloseParty", work).await?;
        self.run_errands(ctx).await?;
        Ok(true)
    }
}

impl<O: Outside> ClosureParticipant for MerchantModule<O> {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let obligations = self
            .owed(ctx, request.party_id)
            .await
            .map_err(|_| again())?;
        Ok(ListObligationsResponse { obligations })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        match self.leave(ctx, request.party_id).await {
            Ok(true) => Ok(CloseResponse {}),
            Ok(false) | Err(_) => Err(again().into()),
        }
    }
}

/// Nothing is ended yet, or nobody knows: who closes asks again.
fn again() -> Refusal<NoError> {
    let after = Duration::from_secs(60);
    Refusal::from(GeneralError::DependencyUnavailable { after })
}
