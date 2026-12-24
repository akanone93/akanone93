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
    ApproveSubmissionRequest, ApproveSubmissionResponse, CancelReportRequest, CancelReportResponse,
    DownloadReportRequest, DownloadReportResponse, GetFiguresRequest, GetFiguresResponse,
    GetReportRequest, GetReportResponse, GetSubmissionRequest, GetSubmissionResponse,
    ListDeliveriesRequest, ListDeliveriesResponse, ListObligationsRequest, ListObligationsResponse,
    ListReportsRequest, ListReportsResponse, PrepareSubmissionRequest, PrepareSubmissionResponse,
    PrepareSuspiciousReportRequest, PrepareSuspiciousReportResponse, RepeatDeliveryRequest,
    RepeatDeliveryResponse, ReportApi, ReportError, RequestReportRequest, RequestReportResponse,
    SubmitReportRequest, SubmitReportResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct ReportModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ReportError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ReportError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<ReportError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl ReportApi for ReportModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads list_reports(op::ListReports, ListReportsRequest) -> ListReportsResponse;
    writes request_report(op::RequestReport, RequestReportRequest) -> RequestReportResponse;
    writes cancel_report(op::CancelReport, CancelReportRequest) -> CancelReportResponse;
    reads get_report(op::GetReport, GetReportRequest) -> GetReportResponse;
    writes download_report(op::DownloadReport, DownloadReportRequest) -> DownloadReportResponse;
    reads list_obligations(op::ListObligations, ListObligationsRequest) -> ListObligationsResponse;
    reads get_submission(op::GetSubmission, GetSubmissionRequest) -> GetSubmissionResponse;
    writes prepare_submission(op::PrepareSubmission, PrepareSubmissionRequest) -> PrepareSubmissionResponse;
    writes approve_submission(op::ApproveSubmission, ApproveSubmissionRequest) -> ApproveSubmissionResponse;
    acts submit_report(op::SubmitReport, SubmitReportRequest) -> SubmitReportResponse;
    writes prepare_suspicious_report(op::PrepareSuspiciousReport, PrepareSuspiciousReportRequest) -> PrepareSuspiciousReportResponse;
    writes repeat_delivery(op::RepeatDelivery, RepeatDeliveryRequest) -> RepeatDeliveryResponse;
    reads list_deliveries(op::ListDeliveries, ListDeliveriesRequest) -> ListDeliveriesResponse;
    reads get_figures(op::GetFigures, GetFiguresRequest) -> GetFiguresResponse;
}
