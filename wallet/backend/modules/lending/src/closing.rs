// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `ClosureParticipant` (LND-150): what keeps a customer, and the end of open applications.

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, op as closure,
};
use kit_contract::{Admitted, DbStore, Halt, NoError, Refusal, Wire};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::parts::LendingModule;
use crate::queries::{Obligations, WithdrawOpen};

fn closing(fault: Fault) -> Refusal<NoError> {
    match fault {
        Fault::General(error) => error.into(),
        Fault::Database(error) => {
            let general = error.general();
            general
                .unwrap_or(kit_errors::GeneralError::StoppedForSafety)
                .into()
        }
        _ => kit_errors::GeneralError::StoppedForSafety.into(),
    }
}

impl ClosureParticipant for LendingModule {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        let party = request.party_id.to_string();
        let found = ctx
            .read_boxed(|rx| {
                let party = party.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Obligations>((&party,)).await?) })
            })
            .await
            .map_err(closing)?;
        let one = |(what, id): (String, String)| -> Value {
            if what == "loan" {
                json!({"kind": "OBLIGATION_KIND_LOAN", "reference": id, "action": "lending.PrepareRepayment"})
            } else {
                json!({"kind": "OBLIGATION_KIND_OTHER", "action": "lending.AnswerGuarantee"})
            }
        };
        let obligations: Vec<Value> = found.into_iter().map(one).collect();
        ListObligationsResponse::accept(json!({ "obligations": obligations }))
            .map_err(|_| closing(Fault::Damaged))
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let party = request.party_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "lending.Close",
            "withdraw",
            Moment::BeforeChange,
        ));
        // Doing it again finds nothing open.
        ctx.transaction_boxed(Cause::operation("lending.Close"), |tx| {
            let party = party.clone();
            Box::pin(async move {
                tx.run::<WithdrawOpen>((&party,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(closing)?;
        CloseResponse::accept(json!({})).map_err(|_| closing(Fault::Damaged).into())
    }
}
