// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One that is not built answers `FeatureDisabled`.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use std::sync::Arc;

use aws_lc_rs::hmac;

use kit_contract::{Admitted, DbStore, Declared, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, Instant, PartyId};

use crate::fault::refusal;
use crate::{Answer, Unavailable};
use crate::{
    DeleteBudgetRequest, DeleteBudgetResponse, ExportRequest, ExportResponse, Fault,
    GetCreditScoreRequest, GetCreditScoreResponse, GetForecastRequest, GetForecastResponse,
    GetOverviewRequest, GetOverviewResponse, GetQualityRequest, GetQualityResponse,
    GetSpendingRequest, GetSpendingResponse, GetYearSummaryRequest, GetYearSummaryResponse,
    InsightApi, InsightError, ListBudgetsRequest, ListBudgetsResponse, ListRecurringRequest,
    ListRecurringResponse, Others, RecalculateRequest, RecalculateResponse, SetBudgetRequest,
    SetBudgetResponse, SetCategoryRequest, SetCategoryResponse, SetRecurringRequest,
    SetRecurringResponse, Settings, Source, UpcomingSource, op,
};

/// The module over its database. It keeps nothing in memory.
#[derive(Clone)]
pub struct InsightModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) settings: Arc<Settings>,
    pub(crate) others: Arc<dyn Others>,
    /// The sources of upcoming items that are joined; a forecast without one is incomplete.
    pub(crate) sources: Vec<(Source, Arc<dyn UpcomingSource>)>,
    pub(crate) boundaries: Boundaries,
    /// Makes the hash of an external receiver.
    pub(crate) key: hmac::Key,
}

impl InsightModule {
    /// The module with its settings, the others that it asks and the key of its hashes.
    ///
    /// # Errors
    /// The key of a setting that is out of its bounds.
    pub fn new(
        clock: Arc<dyn Clock>,
        settings: Settings,
        others: Arc<dyn Others>,
        key: &[u8; 32],
    ) -> Result<Self, &'static str> {
        settings.check()?;
        Ok(Self {
            clock,
            settings: Arc::new(settings),
            others,
            sources: Vec::new(),
            boundaries: Boundaries::default(),
            key: hmac::Key::new(hmac::HMAC_SHA256, key),
        })
    }

    /// The same module with one source of upcoming items joined.
    #[must_use]
    pub fn joined(mut self, source: Source, of: Arc<dyn UpcomingSource>) -> Self {
        self.sources.push((source, of));
        self
    }

    /// An answer of another part, or none where it takes too long.
    pub(crate) async fn in_time<T>(&self, answer: Answer<'_, T>) -> Result<T, Unavailable> {
        let within = self.settings.answer_within;
        let answered = tokio::time::timeout(within, answer).await;
        answered.unwrap_or(Err(Unavailable))
    }

    /// The same module, whose step boundaries a test watches.
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }
}

impl core::fmt::Debug for InsightModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("InsightModule")
    }
}

/// The person who has signed in: every result that is read or changed is that person's own
/// (`INS-007`).
pub(crate) fn session_party<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let session = admitted.evidence().session();
    session
        .map(kit_contract::Session::party)
        .ok_or(Fault::General(GeneralError::NotAuthenticated))
}

/// A time of the database, which the queries write in the form of the interface.
pub(crate) fn instant(text: &str) -> Result<Instant, Fault> {
    Instant::parse(text).map_err(|_| Fault::Damaged("time"))
}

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

impl InsightApi for InsightModule {
    type Store = DbStore;

    async fn get_overview(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetOverview>,
        _: GetOverviewRequest,
    ) -> Result<GetOverviewResponse, Refusal<InsightError>> {
        self.overview(ctx, admitted).await.map_err(refusal)
    }

    async fn set_category(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetCategory>,
        request: SetCategoryRequest,
    ) -> Result<SetCategoryResponse, Refusal<InsightError>> {
        self.correct(tx, admitted, &request).await.map_err(refusal)
    }

    async fn get_quality(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetQuality>,
        _: GetQualityRequest,
    ) -> Result<GetQualityResponse, Refusal<InsightError>> {
        self.quality(ctx).await.map_err(refusal)
    }

    async fn get_spending(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetSpending>,
        request: GetSpendingRequest,
    ) -> Result<GetSpendingResponse, Refusal<InsightError>> {
        self.spending(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn export(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Export>,
        request: ExportRequest,
    ) -> Result<ExportResponse, Refusal<InsightError>> {
        self.file(ctx, admitted, &request).await.map_err(refusal)
    }

    async fn set_budget(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetBudget>,
        request: SetBudgetRequest,
    ) -> Result<SetBudgetResponse, Refusal<InsightError>> {
        self.put_budget(tx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn delete_budget(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::DeleteBudget>,
        request: DeleteBudgetRequest,
    ) -> Result<DeleteBudgetResponse, Refusal<InsightError>> {
        self.end_budget(tx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn list_budgets(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListBudgets>,
        _: ListBudgetsRequest,
    ) -> Result<ListBudgetsResponse, Refusal<InsightError>> {
        self.budgets(ctx, admitted).await.map_err(refusal)
    }

    async fn list_recurring(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRecurring>,
        _: ListRecurringRequest,
    ) -> Result<ListRecurringResponse, Refusal<InsightError>> {
        self.recurring_list(ctx, admitted).await.map_err(refusal)
    }

    async fn set_recurring(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetRecurring>,
        request: SetRecurringRequest,
    ) -> Result<SetRecurringResponse, Refusal<InsightError>> {
        self.decide(tx, admitted, &request).await.map_err(refusal)
    }

    async fn get_forecast(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetForecast>,
        request: GetForecastRequest,
    ) -> Result<GetForecastResponse, Refusal<InsightError>> {
        self.forecast(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn get_credit_score(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCreditScore>,
        request: GetCreditScoreRequest,
    ) -> Result<GetCreditScoreResponse, Halt<InsightError>> {
        let done = self.score(ctx, admitted, &request).await;
        done.map_err(|fault| refusal(fault).into())
    }

    async fn get_year_summary(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetYearSummary>,
        request: GetYearSummaryRequest,
    ) -> Result<GetYearSummaryResponse, Refusal<InsightError>> {
        self.year(ctx, admitted, &request).await.map_err(refusal)
    }

    // The one list of the operations that are not built.
    unbuilt!(writes recalculate(op::Recalculate, RecalculateRequest) -> RecalculateResponse);
}
