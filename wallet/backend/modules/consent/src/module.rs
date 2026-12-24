// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use kit_contract::{Admitted, DbStore, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::{
    CancelPrivacyRequestRequest, CancelPrivacyRequestResponse, CheckRequest, CheckResponse,
    ConfirmClosedRequest, ConfirmClosedResponse, ConsentApi, ConsentError,
    DecidePrivacyRequestRequest, DecidePrivacyRequestResponse, GetPrivacyRequestRequest,
    GetPrivacyRequestResponse, GetRegisterRequest, GetRegisterResponse, GetRetentionReportRequest,
    GetRetentionReportResponse, GiveRequest, GiveResponse, LiftHoldRequest, LiftHoldResponse,
    ListAffectedRequest, ListAffectedResponse, ListHoldsRequest, ListHoldsResponse,
    ListIncidentsRequest, ListIncidentsResponse, ListPartnerAccessRequest,
    ListPartnerAccessResponse, ListPrivacyRequestsRequest, ListPrivacyRequestsResponse,
    ListRequest, ListResponse, PlaceHoldRequest, PlaceHoldResponse, PreviewDeletionRequest,
    PreviewDeletionResponse, RecordIncidentRequest, RecordIncidentResponse, ReportUseRequest,
    ReportUseResponse, StartPrivacyRequestRequest, StartPrivacyRequestResponse, SubmitPartRequest,
    SubmitPartResponse, UpdateIncidentRequest, UpdateIncidentResponse, WithdrawRequest,
    WithdrawResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct ConsentModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ConsentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ConsentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl ConsentApi for ConsentModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    writes give(op::Give, GiveRequest) -> GiveResponse;
    writes withdraw(op::Withdraw, WithdrawRequest) -> WithdrawResponse;
    reads check(op::Check, CheckRequest) -> CheckResponse;
    reads list(op::List, ListRequest) -> ListResponse;
    reads list_partner_access(op::ListPartnerAccess, ListPartnerAccessRequest) -> ListPartnerAccessResponse;
    writes report_use(op::ReportUse, ReportUseRequest) -> ReportUseResponse;
    writes start_privacy_request(op::StartPrivacyRequest, StartPrivacyRequestRequest) -> StartPrivacyRequestResponse;
    reads preview_deletion(op::PreviewDeletion, PreviewDeletionRequest) -> PreviewDeletionResponse;
    reads get_privacy_request(op::GetPrivacyRequest, GetPrivacyRequestRequest) -> GetPrivacyRequestResponse;
    reads list_privacy_requests(op::ListPrivacyRequests, ListPrivacyRequestsRequest) -> ListPrivacyRequestsResponse;
    writes cancel_privacy_request(op::CancelPrivacyRequest, CancelPrivacyRequestRequest) -> CancelPrivacyRequestResponse;
    writes decide_privacy_request(op::DecidePrivacyRequest, DecidePrivacyRequestRequest) -> DecidePrivacyRequestResponse;
    writes submit_part(op::SubmitPart, SubmitPartRequest) -> SubmitPartResponse;
    writes confirm_closed(op::ConfirmClosed, ConfirmClosedRequest) -> ConfirmClosedResponse;
    writes place_hold(op::PlaceHold, PlaceHoldRequest) -> PlaceHoldResponse;
    writes lift_hold(op::LiftHold, LiftHoldRequest) -> LiftHoldResponse;
    reads get_retention_report(op::GetRetentionReport, GetRetentionReportRequest) -> GetRetentionReportResponse;
    reads get_register(op::GetRegister, GetRegisterRequest) -> GetRegisterResponse;
    writes record_incident(op::RecordIncident, RecordIncidentRequest) -> RecordIncidentResponse;
    writes update_incident(op::UpdateIncident, UpdateIncidentRequest) -> UpdateIncidentResponse;
    reads list_affected(op::ListAffected, ListAffectedRequest) -> ListAffectedResponse;
    reads list_holds(op::ListHolds, ListHoldsRequest) -> ListHoldsResponse;
    reads list_incidents(op::ListIncidents, ListIncidentsRequest) -> ListIncidentsResponse;
}
