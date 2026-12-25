// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::{
    DeleteBudgetRequest, DeleteBudgetResponse, ExportRequest, ExportResponse,
    GetCreditScoreRequest, GetCreditScoreResponse, GetForecastRequest, GetForecastResponse,
    GetOverviewRequest, GetOverviewResponse, GetQualityRequest, GetQualityResponse,
    GetSpendingRequest, GetSpendingResponse, GetYearSummaryRequest, GetYearSummaryResponse,
    InsightApi, InsightError, ListBudgetsRequest, ListBudgetsResponse, ListRecurringRequest,
    ListRecurringResponse, RecalculateRequest, RecalculateResponse, SetBudgetRequest,
    SetBudgetResponse, SetCategoryRequest, SetCategoryResponse, SetRecurringRequest,
    SetRecurringResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct InsightModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<InsightError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<InsightError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<InsightError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl InsightApi for InsightModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads get_overview(op::GetOverview, GetOverviewRequest) -> GetOverviewResponse;
    reads get_spending(op::GetSpending, GetSpendingRequest) -> GetSpendingResponse;
    writes set_category(op::SetCategory, SetCategoryRequest) -> SetCategoryResponse;
    reads export(op::Export, ExportRequest) -> ExportResponse;
    writes set_budget(op::SetBudget, SetBudgetRequest) -> SetBudgetResponse;
    writes delete_budget(op::DeleteBudget, DeleteBudgetRequest) -> DeleteBudgetResponse;
    reads list_budgets(op::ListBudgets, ListBudgetsRequest) -> ListBudgetsResponse;
    reads list_recurring(op::ListRecurring, ListRecurringRequest) -> ListRecurringResponse;
    writes set_recurring(op::SetRecurring, SetRecurringRequest) -> SetRecurringResponse;
    reads get_forecast(op::GetForecast, GetForecastRequest) -> GetForecastResponse;
    acts get_credit_score(op::GetCreditScore, GetCreditScoreRequest) -> GetCreditScoreResponse;
    reads get_year_summary(op::GetYearSummary, GetYearSummaryRequest) -> GetYearSummaryResponse;
    writes recalculate(op::Recalculate, RecalculateRequest) -> RecalculateResponse;
    reads get_quality(op::GetQuality, GetQualityRequest) -> GetQualityResponse;
}
