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
    AddEvidenceRequest, AddEvidenceResponse, AnswerInformationRequestRequest,
    AnswerInformationRequestResponse, ApproveSuspicionReportRequest,
    ApproveSuspicionReportResponse, AssignCaseRequest, AssignCaseResponse,
    CloseInformationRequestRequest, CloseInformationRequestResponse, ConfirmListEntryRequest,
    ConfirmListEntryResponse, DecideCaseRequest, DecideCaseResponse, DecideRequest, DecideResponse,
    EndListEntryRequest, EndListEntryResponse, FindListEntriesRequest, FindListEntriesResponse,
    GetCaseRequest, GetCaseResponse, GetDecisionRequest, GetDecisionResponse,
    GetInformationRequestRequest, GetInformationRequestResponse, GetPartyRatingRequest,
    GetPartyRatingResponse, GetRuleQualityRequest, GetRuleQualityResponse,
    GetSuspicionReportRequest, GetSuspicionReportResponse, KeepAmountRequest, KeepAmountResponse,
    LinkCasesRequest, LinkCasesResponse, ListCasesRequest, ListCasesResponse,
    ListStaffLinksRequest, ListStaffLinksResponse, ListSuspicionReportsRequest,
    ListSuspicionReportsResponse, OpenCaseRequest, OpenCaseResponse, PutListEntryRequest,
    PutListEntryResponse, PutStaffLinkRequest, PutStaffLinkResponse, ReceiveListUpdateRequest,
    ReceiveListUpdateResponse, ReceiveScreeningResultRequest, ReceiveScreeningResultResponse,
    RecordWarningAnswerRequest, RecordWarningAnswerResponse, ReleaseAmountRequest,
    ReleaseAmountResponse, RequestInformationRequest, RequestInformationResponse,
    ReturnCaseRequest, ReturnCaseResponse, RiskApi, RiskError, ScreenRequest, ScreenResponse,
    SetProtectionRequest, SetProtectionResponse, SetRatingRequest, SetRatingResponse,
    StartSilentRunRequest, StartSilentRunResponse, StopSilentRunRequest, StopSilentRunResponse,
    TrialRulesRequest, TrialRulesResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct RiskModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<RiskError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<RiskError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<RiskError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl RiskApi for RiskModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    acts decide(op::Decide, DecideRequest) -> DecideResponse;
    writes set_protection(op::SetProtection, SetProtectionRequest) -> SetProtectionResponse;
    writes record_warning_answer(op::RecordWarningAnswer, RecordWarningAnswerRequest) -> RecordWarningAnswerResponse;
    acts keep_amount(op::KeepAmount, KeepAmountRequest) -> KeepAmountResponse;
    acts release_amount(op::ReleaseAmount, ReleaseAmountRequest) -> ReleaseAmountResponse;
    acts screen(op::Screen, ScreenRequest) -> ScreenResponse;
    reads get_party_rating(op::GetPartyRating, GetPartyRatingRequest) -> GetPartyRatingResponse;
    writes set_rating(op::SetRating, SetRatingRequest) -> SetRatingResponse;
    reads get_decision(op::GetDecision, GetDecisionRequest) -> GetDecisionResponse;
    writes open_case(op::OpenCase, OpenCaseRequest) -> OpenCaseResponse;
    reads list_cases(op::ListCases, ListCasesRequest) -> ListCasesResponse;
    reads get_case(op::GetCase, GetCaseRequest) -> GetCaseResponse;
    writes assign_case(op::AssignCase, AssignCaseRequest) -> AssignCaseResponse;
    writes return_case(op::ReturnCase, ReturnCaseRequest) -> ReturnCaseResponse;
    writes link_cases(op::LinkCases, LinkCasesRequest) -> LinkCasesResponse;
    writes add_evidence(op::AddEvidence, AddEvidenceRequest) -> AddEvidenceResponse;
    writes decide_case(op::DecideCase, DecideCaseRequest) -> DecideCaseResponse;
    writes request_information(op::RequestInformation, RequestInformationRequest) -> RequestInformationResponse;
    writes close_information_request(op::CloseInformationRequest, CloseInformationRequestRequest) -> CloseInformationRequestResponse;
    reads get_information_request(op::GetInformationRequest, GetInformationRequestRequest) -> GetInformationRequestResponse;
    writes answer_information_request(op::AnswerInformationRequest, AnswerInformationRequestRequest) -> AnswerInformationRequestResponse;
    writes put_list_entry(op::PutListEntry, PutListEntryRequest) -> PutListEntryResponse;
    writes confirm_list_entry(op::ConfirmListEntry, ConfirmListEntryRequest) -> ConfirmListEntryResponse;
    writes end_list_entry(op::EndListEntry, EndListEntryRequest) -> EndListEntryResponse;
    reads find_list_entries(op::FindListEntries, FindListEntriesRequest) -> FindListEntriesResponse;
    acts trial_rules(op::TrialRules, TrialRulesRequest) -> TrialRulesResponse;
    writes start_silent_run(op::StartSilentRun, StartSilentRunRequest) -> StartSilentRunResponse;
    acts stop_silent_run(op::StopSilentRun, StopSilentRunRequest) -> StopSilentRunResponse;
    reads get_rule_quality(op::GetRuleQuality, GetRuleQualityRequest) -> GetRuleQualityResponse;
    writes approve_suspicion_report(op::ApproveSuspicionReport, ApproveSuspicionReportRequest) -> ApproveSuspicionReportResponse;
    writes get_suspicion_report(op::GetSuspicionReport, GetSuspicionReportRequest) -> GetSuspicionReportResponse;
    writes put_staff_link(op::PutStaffLink, PutStaffLinkRequest) -> PutStaffLinkResponse;
    reads list_staff_links(op::ListStaffLinks, ListStaffLinksRequest) -> ListStaffLinksResponse;
    reads list_suspicion_reports(op::ListSuspicionReports, ListSuspicionReportsRequest) -> ListSuspicionReportsResponse;
    writes receive_list_update(op::ReceiveListUpdate, ReceiveListUpdateRequest) -> ReceiveListUpdateResponse;
    writes receive_screening_result(op::ReceiveScreeningResult, ReceiveScreeningResultRequest) -> ReceiveScreeningResultResponse;
}
