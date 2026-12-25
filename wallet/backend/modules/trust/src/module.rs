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
    AddToReportRequest, AddToReportResponse, AnswerInvitationRequest, AnswerInvitationResponse,
    AnswerWarningRequest, AnswerWarningResponse, CreateStopCodeRequest, CreateStopCodeResponse,
    EndFraudNoticeRequest, EndFraudNoticeResponse, EndStopCodeRequest, EndStopCodeResponse,
    GetEmergencyStopRequest, GetEmergencyStopResponse, GetProtectionRequest, GetProtectionResponse,
    GetReportRequest, GetReportResponse, GetSecurityOverviewRequest, GetSecurityOverviewResponse,
    GetWarningReportRequest, GetWarningReportResponse, GetWarningRequest, GetWarningResponse,
    InviteTrustedPersonRequest, InviteTrustedPersonResponse, KeepStopRequest, KeepStopResponse,
    LiftEmergencyStopRequest, LiftEmergencyStopResponse, ListReportsRequest, ListReportsResponse,
    PublishFraudNoticeRequest, PublishFraudNoticeResponse, PutOffPointRequest, PutOffPointResponse,
    RemoveTrustedPersonRequest, RemoveTrustedPersonResponse, ReportForRequest, ReportForResponse,
    ReportFraudRequest, ReportFraudResponse, ResignRequest, ResignResponse,
    SetEmergencyStopRequest, SetEmergencyStopResponse, SetProtectionRequest, SetProtectionResponse,
    TrustApi, TrustError, WithdrawReportRequest, WithdrawReportResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct TrustModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<TrustError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<TrustError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<TrustError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl TrustApi for TrustModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads get_security_overview(op::GetSecurityOverview, GetSecurityOverviewRequest) -> GetSecurityOverviewResponse;
    writes put_off_point(op::PutOffPoint, PutOffPointRequest) -> PutOffPointResponse;
    acts set_emergency_stop(op::SetEmergencyStop, SetEmergencyStopRequest) -> SetEmergencyStopResponse;
    reads get_emergency_stop(op::GetEmergencyStop, GetEmergencyStopRequest) -> GetEmergencyStopResponse;
    acts keep_stop(op::KeepStop, KeepStopRequest) -> KeepStopResponse;
    acts lift_emergency_stop(op::LiftEmergencyStop, LiftEmergencyStopRequest) -> LiftEmergencyStopResponse;
    acts create_stop_code(op::CreateStopCode, CreateStopCodeRequest) -> CreateStopCodeResponse;
    acts end_stop_code(op::EndStopCode, EndStopCodeRequest) -> EndStopCodeResponse;
    reads get_protection(op::GetProtection, GetProtectionRequest) -> GetProtectionResponse;
    acts set_protection(op::SetProtection, SetProtectionRequest) -> SetProtectionResponse;
    acts invite_trusted_person(op::InviteTrustedPerson, InviteTrustedPersonRequest) -> InviteTrustedPersonResponse;
    acts remove_trusted_person(op::RemoveTrustedPerson, RemoveTrustedPersonRequest) -> RemoveTrustedPersonResponse;
    acts answer_invitation(op::AnswerInvitation, AnswerInvitationRequest) -> AnswerInvitationResponse;
    acts resign(op::Resign, ResignRequest) -> ResignResponse;
    reads get_warning(op::GetWarning, GetWarningRequest) -> GetWarningResponse;
    acts answer_warning(op::AnswerWarning, AnswerWarningRequest) -> AnswerWarningResponse;
    acts report_fraud(op::ReportFraud, ReportFraudRequest) -> ReportFraudResponse;
    acts add_to_report(op::AddToReport, AddToReportRequest) -> AddToReportResponse;
    acts withdraw_report(op::WithdrawReport, WithdrawReportRequest) -> WithdrawReportResponse;
    reads get_report(op::GetReport, GetReportRequest) -> GetReportResponse;
    reads list_reports(op::ListReports, ListReportsRequest) -> ListReportsResponse;
    acts report_for(op::ReportFor, ReportForRequest) -> ReportForResponse;
    writes publish_fraud_notice(op::PublishFraudNotice, PublishFraudNoticeRequest) -> PublishFraudNoticeResponse;
    writes end_fraud_notice(op::EndFraudNotice, EndFraudNoticeRequest) -> EndFraudNoticeResponse;
    reads get_warning_report(op::GetWarningReport, GetWarningReportRequest) -> GetWarningReportResponse;
}
