// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations.

use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};

use crate::model::refusal;
use crate::{
    Alerts, ApproveSubmissionRequest, ApproveSubmissionResponse, Books, CancelReportRequest,
    CancelReportResponse, Cases, Configuration, Delivery, DownloadReportRequest,
    DownloadReportResponse, FileKey, Files, GetFiguresRequest, GetFiguresResponse,
    GetReportRequest, GetReportResponse, GetSubmissionRequest, GetSubmissionResponse,
    ListDeliveriesRequest, ListDeliveriesResponse, ListObligationsRequest, ListObligationsResponse,
    ListReportsRequest, ListReportsResponse, PrepareSubmissionRequest, PrepareSubmissionResponse,
    PrepareSuspiciousReportRequest, PrepareSuspiciousReportResponse, PseudonymKey,
    RepeatDeliveryRequest, RepeatDeliveryResponse, ReportApi, ReportError, RequestReportRequest,
    RequestReportResponse, Settings, Staff, SubmitReportRequest, SubmitReportResponse, op,
};

/// What the module is built with.
pub struct Outside {
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// Random bytes for IDs.
    pub random: Arc<dyn Random>,
    /// Settings.
    pub configuration: Arc<dyn Configuration>,
    /// The owner modules of the data.
    pub books: Arc<dyn Books>,
    /// The cases of `risk`.
    pub cases: Arc<dyn Cases>,
    /// Members of staff.
    pub staff: Arc<dyn Staff>,
    /// Object storage.
    pub files: Arc<dyn Files>,
    /// The way to the authority.
    pub delivery: Arc<dyn Delivery>,
    /// The way to the general ledger of the bank.
    pub general_ledger: Arc<dyn Delivery>,
    /// The way to the warehouse of this institution.
    pub warehouse: Arc<dyn Delivery>,
    /// The key of the pseudonyms.
    pub pseudonyms: PseudonymKey,
    /// The way of yearly statements to customers.
    pub statements: Arc<dyn crate::Statements>,
    /// Alerts.
    pub alerts: Arc<dyn Alerts>,
    /// The key of files and reasons.
    pub key: FileKey,
}

/// The module over its database.
pub struct ReportModule {
    pub(crate) outside: Outside,
    pub(crate) boundaries: Boundaries,
}

impl core::fmt::Debug for ReportModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ReportModule")
    }
}

impl ReportModule {
    /// Hands the module boundaries that tell a test of each step (`VER-050`).
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// The module with what it needs.
    #[must_use]
    pub fn new(outside: Outside) -> Self {
        Self {
            outside,
            boundaries: Boundaries::default(),
        }
    }

    pub(crate) fn now(&self) -> i64 {
        self.outside.clock.now().unix_millis()
    }

    pub(crate) fn clock(&self) -> &dyn Clock {
        &*self.outside.clock
    }

    pub(crate) fn random(&self) -> &dyn Random {
        &*self.outside.random
    }

    pub(crate) fn settings(&self) -> Arc<Settings> {
        self.outside.configuration.current()
    }
}

type Tx<'a> = <DbStore as Store>::Transaction<'a>;

impl ReportApi for ReportModule {
    type Store = DbStore;

    async fn list_reports(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ListReports>,
        request: ListReportsRequest,
    ) -> Result<ListReportsResponse, Refusal<ReportError>> {
        self.list(context, admitted, request).await.map_err(refusal)
    }

    async fn request_report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestReport>,
        request: RequestReportRequest,
    ) -> Result<RequestReportResponse, Refusal<ReportError>> {
        self.request(tx, admitted, request).await.map_err(refusal)
    }

    async fn cancel_report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelReport>,
        request: CancelReportRequest,
    ) -> Result<CancelReportResponse, Refusal<ReportError>> {
        self.cancel(tx, admitted, request).await.map_err(refusal)
    }

    async fn get_report(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetReport>,
        request: GetReportRequest,
    ) -> Result<GetReportResponse, Refusal<ReportError>> {
        self.get(context, admitted, request).await.map_err(refusal)
    }

    async fn download_report(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::DownloadReport>,
        request: DownloadReportRequest,
    ) -> Result<DownloadReportResponse, Halt<ReportError>> {
        let outcome = self.download(context, admitted, request).await;
        outcome.map_err(|fault| Halt::from(refusal(fault)))
    }

    async fn list_obligations(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ListObligations>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<ReportError>> {
        self.list_returns(context, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn get_submission(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetSubmission>,
        request: GetSubmissionRequest,
    ) -> Result<GetSubmissionResponse, Refusal<ReportError>> {
        self.get_return(context, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn prepare_submission(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareSubmission>,
        request: PrepareSubmissionRequest,
    ) -> Result<PrepareSubmissionResponse, Refusal<ReportError>> {
        self.prepare(tx, admitted, request).await.map_err(refusal)
    }

    async fn approve_submission(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ApproveSubmission>,
        request: ApproveSubmissionRequest,
    ) -> Result<ApproveSubmissionResponse, Refusal<ReportError>> {
        self.approve(tx, admitted, request).await.map_err(refusal)
    }

    async fn submit_report(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::SubmitReport>,
        request: SubmitReportRequest,
    ) -> Result<SubmitReportResponse, Halt<ReportError>> {
        let outcome = self.submit(context, admitted, request).await;
        outcome.map_err(|fault| Halt::from(refusal(fault)))
    }

    async fn prepare_suspicious_report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareSuspiciousReport>,
        request: PrepareSuspiciousReportRequest,
    ) -> Result<PrepareSuspiciousReportResponse, Refusal<ReportError>> {
        self.prepare_suspicious(tx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn repeat_delivery(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RepeatDelivery>,
        request: RepeatDeliveryRequest,
    ) -> Result<RepeatDeliveryResponse, Refusal<ReportError>> {
        self.repeat(tx, admitted, request).await.map_err(refusal)
    }

    async fn list_deliveries(
        &self,
        context: &mut Context,
        _: &Admitted<op::ListDeliveries>,
        request: ListDeliveriesRequest,
    ) -> Result<ListDeliveriesResponse, Refusal<ReportError>> {
        self.deliveries(context, request).await.map_err(refusal)
    }

    async fn get_figures(
        &self,
        context: &mut Context,
        _: &Admitted<op::GetFigures>,
        request: GetFiguresRequest,
    ) -> Result<GetFiguresResponse, Refusal<ReportError>> {
        self.figures(context, request).await.map_err(refusal)
    }
}
