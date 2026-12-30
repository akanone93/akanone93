// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module in the closure of a customer (`RCH-082`): it owes nothing and forgets the
//! preferences, the window and what was told to the person. Counts name nobody and stay.

use core::time::Duration;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, op,
};
use kit_contract::{Admitted, DbStore, Halt, NoError, Refusal};
use kit_db::{Cause, Context, DbError, IdempotencyKey, RowId};
use kit_errors::RecordId;
use kit_errors::{GeneralError, ToRead, UnknownCode, Unresolved};
use kit_flow::{Boundary, Moment};

use crate::ReachModule;
use crate::once::caller_name;
use crate::preferences::row_of;
use crate::queries::ForgetCustomer;

impl ClosureParticipant for ReachModule {
    type Store = DbStore;

    #[expect(clippy::unused_async_trait_impl, reason = "it reads no database")]
    async fn list_obligations(
        &self,
        _: &mut Context,
        _: &Admitted<op::ListObligations>,
        _: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        Ok(ListObligationsResponse {
            obligations: Vec::new(),
        })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        let party = request.party_id;
        let row = row_of(party);
        let kinds = ["customer", "agent", "merchant", "business"];
        let callers: Vec<_> = kinds
            .iter()
            .map(|kind| caller_name(kind, &party.to_string()))
            .collect();
        let callers = &callers;
        let boundary = Boundary::new("reach.Close", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done = ctx
            .transaction_boxed(Cause::operation("reach.Close"), |tx| {
                Box::pin(async move {
                    tx.optional::<ForgetCustomer>((row, callers)).await?;
                    Ok::<_, DbError>(())
                })
            })
            .await;
        let unavailable = || {
            let after = Duration::from_secs(1);
            Halt::from(Refusal::from(GeneralError::DependencyUnavailable { after }))
        };
        match done {
            Ok(()) => Ok(CloseResponse {}),
            // Whether the rows are gone is not known: the closure's own record says so.
            Err(DbError::OutcomeUnknown { .. }) => {
                let closure = RowId::new(request.closure_id.to_bytes());
                let record = RecordId::parse(&IdempotencyKey::of_row(closure).to_string());
                let record = record.ok_or_else(unavailable)?;
                let read = ToRead::from(record);
                Err(Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, read).into())
            }
            Err(_) => Err(unavailable()),
        }
    }
}
