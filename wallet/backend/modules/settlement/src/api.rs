// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the interface. The approval that the end of a payout account needs cannot
//! be met by a program, see the module document.

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store, Wire};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::Instant;
use serde_json::{Value, json};

use crate::change::{OWNER, REPORT};
use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, code, load, read, rows};
use crate::ports::Outside;
use crate::queries::{Lines, ListBatchRows, Paper, ReserveOf};

/// The most lines of a batch as a page; a larger one is given as a table.
const MOST_PAPER_LINES: i32 = 50_000;
use crate::work::{put, wire};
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
    SettlementBatchKind, SettlementBatchState, SettlementError, SettlementFileFormat,
    SettlementPayOutPlan, StartReconciliationRequest, StartReconciliationResponse, op,
};

macro_rules! shown {
    ($method:ident($op:ty, $request:ty, $name:literal) -> $answer:ty) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            _: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<SettlementError>> {
            Ok(self.show(ctx, $name, &request).await?)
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

    async fn export_batch(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ExportBatch>,
        request: ExportBatchRequest,
    ) -> Result<ExportBatchResponse, Refusal<SettlementError>> {
        Ok(self.export(ctx, admitted, &request).await?)
    }

    async fn end_payout_account(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndPayoutAccount>,
        request: EndPayoutAccountRequest,
    ) -> Result<EndPayoutAccountResponse, Halt<SettlementError>> {
        let done = self.end_account(ctx, admitted, &request).await;
        done.map_err(|fault| Halt::from(Refusal::from(fault)))
    }

    shown!(list_positions(op::ListPositions, ListPositionsRequest, "list_positions") -> ListPositionsResponse);
    shown!(get_position(op::GetPosition, GetPositionRequest, "get_position") -> GetPositionResponse);
    async fn pay_counterparty(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PayCounterparty>,
        request: PayCounterpartyRequest,
    ) -> Result<PayCounterpartyResponse, Halt<SettlementError>> {
        Ok(self.pay_out_side(ctx, admitted, &request).await?)
    }

    async fn import_statement(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ImportStatement>,
        request: ImportStatementRequest,
    ) -> Result<ImportStatementResponse, Halt<SettlementError>> {
        Ok(self.import(ctx, admitted, &request).await?)
    }

    shown!(list_statements(op::ListStatements, ListStatementsRequest, "list_statements") -> ListStatementsResponse);
    shown!(get_statement(op::GetStatement, GetStatementRequest, "get_statement") -> GetStatementResponse);
    async fn start_reconciliation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StartReconciliation>,
        request: StartReconciliationRequest,
    ) -> Result<StartReconciliationResponse, Refusal<SettlementError>> {
        Ok(self.start_run(tx, admitted, &request).await?)
    }

    shown!(get_reconciliation(op::GetReconciliation, GetReconciliationRequest, "get_run") -> GetReconciliationResponse);
    shown!(list_exceptions(op::ListExceptions, ListExceptionsRequest, "list_exceptions") -> ListExceptionsResponse);
    shown!(get_exception(op::GetException, GetExceptionRequest, "get_exception") -> GetExceptionResponse);
    async fn resolve_exception(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResolveException>,
        request: ResolveExceptionRequest,
    ) -> Result<ResolveExceptionResponse, Halt<SettlementError>> {
        Ok(self.resolve(ctx, admitted, &request).await?)
    }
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
        self.own(ctx, admitted, counterparty.unwrap_or_default(), REPORT)
            .await?;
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
        self.own(ctx, admitted, batch.counterparty.as_str(), REPORT)
            .await?;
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

    /// What a function of the database shows. Every page says how old it is.
    async fn show<A: Wire>(
        &self,
        ctx: &mut Context,
        name: &str,
        request: &impl Wire,
    ) -> Result<A, Fault> {
        let request = request.write();
        let now = self.clock.now().to_string();
        let day = match name {
            "get_position" => self.outside.business_day().await,
            _ => None,
        };
        let given = json!({"at": now, "day": day});
        let mut found = self.look_up(ctx, name, &request, &given).await?;
        if found.is_null() {
            return Err(not_found());
        }
        put(&mut found, "asOf", now);
        wire(found)
    }

    /// `ExportBatch`: the lines as a table from here, as a page from the part `worker`.
    async fn export(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ExportBatch>,
        request: &ExportBatchRequest,
    ) -> Result<ExportBatchResponse, Fault> {
        let id = request.batch_id.to_string();
        let batch = load(ctx, &id).await?.ok_or_else(not_found)?.batch;
        self.own(ctx, admitted, batch.counterparty.as_str(), REPORT)
            .await?;
        if batch.state == SettlementBatchState::Open {
            return Err(SettlementError::BatchState.into());
        }
        if request.format != SettlementFileFormat::Csv {
            let part = request.part.unwrap_or(1);
            let most = MOST_PAPER_LINES;
            let content = rows!(ctx, Paper, (&*id, most))?.pop();
            let (content,) = content.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
            let page = self.outside.pdf(&content, part).await.map_err(|_| down())?;
            let page = page.filter(|page| (1..=page.parts).contains(&part));
            let page = page.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
            return wire(
                json!({"format": kit_contract::Wire::write(&request.format), "part": part, "parts": page.parts,
                "content": page.content, "fileHash": page.file_hash}),
            );
        }
        let found = self
            .look_up(ctx, "export_batch", &request.write(), &Value::Null)
            .await?;
        if found.is_null() {
            return Err(Fault::General(GeneralError::InvalidRequest {
                field: "part",
            }));
        }
        wire(found)
    }

    async fn plan(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreparePayOutNow>,
        r: PreparePayOutNowRequest,
    ) -> Result<PreparePayOutNowResponse, Fault> {
        let counterparty = r.counterparty.as_str();
        self.own(ctx, admitted, counterparty, OWNER).await?;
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
