// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine as a `ClosureParticipant`: what of a person is not final, and what they owe
//! (MOV-094). The engine keeps its records, so there is nothing to end; a closing that comes
//! while something is open is refused.

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, Obligation, ObligationKind, op,
};
use kit_contract::{Admitted, DbStore, EntityRef, Halt, NoError, Refusal};
use kit_db::Context;
use kit_ids::PartyId;

use crate::MovementError;
use crate::engine::{Engine, Fault};
use crate::owed::entity;
use crate::queries::DebtsOf;
use crate::quote::code;

/// How many rows one reading takes.
const PAGE: u16 = 100;

fn passed(fault: Fault) -> Refusal<NoError> {
    Refusal::Passed(crate::api::refusal(fault).pass())
}

impl Engine {
    /// Everything that keeps this person, page by page, so that nothing is left out.
    async fn closing(&self, ctx: &mut Context, party: PartyId) -> Result<Vec<Obligation>, Fault> {
        let mut all = Vec::new();
        let mut after = None;
        loop {
            let open = self.obligations(ctx, party, after, PAGE).await?;
            for one in &open {
                let reference = EntityRef::parse(&one.movement.to_string());
                all.push(Obligation {
                    kind: ObligationKind::PendingPayment,
                    reference: Some(reference.map_err(|_| Fault::Damaged("movement"))?),
                    action: code("wait")?,
                });
            }
            after = open.last().copied();
            if open.len() < usize::from(PAGE) {
                break;
            }
        }
        let person = party.to_string();
        let mut last = (String::new(), String::new());
        loop {
            let asked = (person.as_str(), last.0.as_str(), last.1.as_str());
            let asked = (i64::from(PAGE), asked.0, asked.1, asked.2);
            let owed = ctx
                .read_boxed(|rx| Box::pin(rx.all::<DebtsOf>(asked)))
                .await?;
            let full = owed.len() == usize::from(PAGE);
            for (owner, currency, _) in owed {
                all.push(Obligation {
                    kind: ObligationKind::Balance,
                    reference: Some(entity(&owner)?),
                    action: code("pay_debt")?,
                });
                last = (owner, currency);
            }
            if !full {
                return Ok(all);
            }
        }
    }
}

impl ClosureParticipant for Engine {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let obligations = self.closing(ctx, request.party_id).await;
        Ok(ListObligationsResponse {
            obligations: obligations.map_err(passed)?,
        })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let open = self.closing(ctx, request.party_id).await;
        let open = open.map_err(|fault| Halt::from(passed(fault)))?;
        if open.is_empty() {
            Ok(CloseResponse {})
        } else {
            let refused = Fault::from(MovementError::IllegalTransition);
            Err(Halt::from(passed(refused)))
        }
    }
}
