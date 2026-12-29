// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the interface. One that is not built yet answers `FeatureDisabled`: the
//! export of a batch, the end of a payout account (its approval cannot be met by a program,
//! see the module document), positions, statements and exceptions.

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, code, load, read, rows};
use crate::ports::Outside;
use crate::queries::{Lines, ListBatchRows, ReserveOf};
use crate::{
    ApproveBatchRequest, ApproveBatchResponse, EndPayoutAccountRequest, EndPayoutAccountResponse,
    ExportBatchRequest, ExportBatchResponse, GetBatchRequest, GetBatchResponse,
    GetExceptionRequest, GetExceptionResponse, GetPositionRequest, GetPositionResponse,
    GetReconciliationRequest, GetReconciliationResponse, GetStatementRequest, GetStatementResponse,
    HoldBatchRequest, HoldBatchResponse, ImportStatementRequest, ImportStatementResponse,
    ListBatchesRequest, ListBatchesResponse, ListExceptionsRequest, ListExceptionsResponse,
    ListPositionsRequest, ListPositionsResponse, ListStatementsRequest, ListStatementsResponse,
    PayCounterpartyRequest, PayCounterpartyResponse, PayOutNowRequest, PayOutNowResponse,
    PreparePayOutNowRequest, PreparePayOutNowResponse, ResolveExceptionRequest,
    ResolveExceptionResponse, SetPayoutAccountRequest, SetPayoutAccountResponse, SettlementApi,
    SettlementBatchKind, SettlementBatchState, SettlementError, SettlementPayOutPlan,
    StartReconciliationRequest, StartReconciliationResponse, op,
};

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        #[expect(
            clippy::unused_async_trait_impl,
            reason = "not built yet: it refuses at once"
        )]
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SettlementError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        #[expect(
            clippy::unused_async_trait_impl,
            reason = "not built yet: it refuses at once"
        )]
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SettlementError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        #[expect(
            clippy::unused_async_trait_impl,
            reason = "not built yet: it refuses at once"
        )]
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<SettlementError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

impl<O: Outside> SettlementApi for SettlementModule<O> {
    type Store = DbStore;

    async fn list_batches(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListBatches>,
        request: ListBatchesRequest,
    ) -> Result<ListBatchesResponse, Refusal<SettlementError>> {
        Ok(self.list(ctx, admitted, &request).await?)
    }

    async fn get_batch(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetBatch>,
        request: GetBatchRequest,
    ) -> Result<GetBatchResponse, Refusal<SettlementError>> {
        Ok(self.one(ctx, admitted, &request).await?)
    }

    async fn prepare_pay_out_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreparePayOutNow>,
        request: PreparePayOutNowRequest,
    ) -> Result<PreparePayOutNowResponse, Refusal<SettlementError>> {
        Ok(self.plan(ctx, admitted, request).await?)
    }

    async fn pay_out_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PayOutNow>,
        request: PayOutNowRequest,
    ) -> Result<PayOutNowResponse, Halt<SettlementError>> {
        Ok(self.at_once(ctx, admitted, &request).await?)
    }

    async fn set_payout_account(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetPayoutAccount>,
        request: SetPayoutAccountRequest,
    ) -> Result<SetPayoutAccountResponse, Halt<SettlementError>> {
        Ok(self.set_account(ctx, admitted, &request).await?)
    }

    async fn approve_batch(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ApproveBatch>,
        request: ApproveBatchRequest,
    ) -> Result<ApproveBatchResponse, Refusal<SettlementError>> {
        Ok(self.approve(tx, admitted, &request).await?)
    }

    async fn hold_batch(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::HoldBatch>,
        request: HoldBatchRequest,
    ) -> Result<HoldBatchResponse, Refusal<SettlementError>> {
        Ok(self.stop_batch(tx, admitted, &request).await?)
    }

    unbuilt!(reads export_batch(op::ExportBatch, ExportBatchRequest) -> ExportBatchResponse);
    async fn end_payout_account(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndPayoutAccount>,
        request: EndPayoutAccountRequest,
    ) -> Result<EndPayoutAccountResponse, Halt<SettlementError>> {
        let done = self.end_account(ctx, admitted, &request).await;
        done.map_err(|fault| Halt::from(Refusal::from(fault)))
    }

    unbuilt!(reads list_positions(op::ListPositions, ListPositionsRequest) -> ListPositionsResponse);
    unbuilt!(reads get_position(op::GetPosition, GetPositionRequest) -> GetPositionResponse);
    unbuilt!(acts pay_counterparty(op::PayCounterparty, PayCounterpartyRequest) -> PayCounterpartyResponse);
    unbuilt!(acts import_statement(op::ImportStatement, ImportStatementRequest) -> ImportStatementResponse);
    unbuilt!(reads list_statements(op::ListStatements, ListStatementsRequest) -> ListStatementsResponse);
    unbuilt!(reads get_statement(op::GetStatement, GetStatementRequest) -> GetStatementResponse);
    unbuilt!(writes start_reconciliation(op::StartReconciliation, StartReconciliationRequest) -> StartReconciliationResponse);
    unbuilt!(reads get_reconciliation(op::GetReconciliation, GetReconciliationRequest) -> GetReconciliationResponse);
    unbuilt!(reads list_exceptions(op::ListExceptions, ListExceptionsRequest) -> ListExceptionsResponse);
    unbuilt!(reads get_exception(op::GetException, GetExceptionRequest) -> GetExceptionResponse);
    unbuilt!(acts resolve_exception(op::ResolveException, ResolveExceptionRequest) -> ResolveExceptionResponse);
}

impl<O: Outside> SettlementModule<O> {
    async fn list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListBatches>,
        r: &ListBatchesRequest,
    ) -> Result<ListBatchesResponse, Fault> {
        let counterparty = r.counterparty.as_ref().map(kit_contract::Code::as_str);
        // A person lists only the own counterparty, never everything.
        self.own(admitted, counterparty.unwrap_or_default()).await?;
        let party = r.party_id.map(|p| p.to_string());
        let day = |d: Option<kit_ids::BusinessDate>| d.map(|d| d.to_string());
        let (from, to) = (day(r.from_date), day(r.to_date));
        // The most that a list of the interface holds.
        let size = r.page_size.unwrap_or(100).clamp(1, 1000);
        let params = (
            counterparty,
            party.as_deref(),
            r.state.map(SettlementBatchState::code),
            r.kind.map(SettlementBatchKind::code),
            from.as_deref(),
            to.as_deref(),
            r.page_token.as_ref().map(kit_contract::Token::as_str),
            i64::from(size),
        );
        let rows = rows!(ctx, ListBatchRows, params)?;
        let full = rows.len() >= usize::try_from(size).unwrap_or(usize::MAX);
        let next = rows.last().filter(|_| full).map(|row| row.1.clone());
        let batches = rows
            .iter()
            .map(|row| read(&row.0))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ListBatchesResponse {
            batches,
            next_page_token: next.map(|id| token(&id)).transpose()?,
            as_of: self.clock.now(),
        })
    }

    async fn one(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetBatch>,
        r: &GetBatchRequest,
    ) -> Result<GetBatchResponse, Fault> {
        let id = r.batch_id.to_string();
        let batch = load(ctx, &id).await?.ok_or_else(not_found)?.batch;
        self.own(admitted, batch.counterparty.as_str()).await?;
        let size = r.page_size.unwrap_or(1000).clamp(1, 1000);
        let after = r
            .page_token
            .as_ref()
            .map_or(Ok(0), |t| t.as_str().parse::<i64>());
        let after = after.map_err(|_| {
            Fault::General(GeneralError::InvalidRequest {
                field: "page_token",
            })
        })?;
        let rows = rows!(ctx, Lines, (id.as_str(), after, i64::from(size)))?;
        let full = rows.len() >= usize::try_from(size).unwrap_or(usize::MAX);
        let next = rows.last().filter(|_| full).map(|row| row.1.to_string());
        let lines = rows
            .iter()
            .map(|row| read(&row.0))
            .collect::<Result<Vec<_>, _>>()?;
        let reserve = rows!(ctx, ReserveOf, (id.as_str(),))?;
        let reserve = reserve
            .iter()
            .map(|row| read(&row.0))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(GetBatchResponse {
            batch,
            reserve,
            lines,
            next_page_token: next.map(|t| token(&t)).transpose()?,
            as_of: self.clock.now(),
        })
    }

    async fn plan(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreparePayOutNow>,
        r: PreparePayOutNowRequest,
    ) -> Result<PreparePayOutNowResponse, Fault> {
        let counterparty = r.counterparty.as_str();
        self.own(admitted, counterparty).await?;
        let currency = r.currency.code();
        let (party, version, _) = self.gate(ctx, counterparty, currency).await?;
        let to = (r.pay_to, &version);
        let destination = self
            .destination(ctx, counterparty, &party, currency, to)
            .await?;
        let preview = self.preview(ctx, counterparty, currency).await?;
        if preview.payout == 0 {
            return Err(SettlementError::NothingToPay.into());
        }
        let arrival: Instant = self.outside.terms(currency).await.ok_or_else(down)?.arrival;
        Ok(PreparePayOutNowResponse {
            plan: SettlementPayOutPlan {
                counterparty: r.counterparty,
                amount: kit_money::Money::new(r.currency, preview.payout),
                charge: kit_money::Money::new(r.currency, preview.charge),
                pay_to: r.pay_to,
                destination_id: Some(code(&destination)?),
                arrival,
            },
        })
    }
}

fn token(text: &str) -> Result<kit_contract::Token, Fault> {
    kit_contract::Token::parse(text).map_err(|_| Fault::Damaged("token"))
}
