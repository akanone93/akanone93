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
    AnswerCallConfirmationRequest, AnswerCallConfirmationResponse, AnswerComplaintRequest,
    AnswerComplaintResponse, AnswerDisputeRequest, AnswerDisputeResponse, AnswerQuestionRequest,
    AnswerQuestionResponse, AppealDisputeRequest, AppealDisputeResponse,
    AskCallConfirmationRequest, AskCallConfirmationResponse, CheckCallCodeRequest,
    CheckCallCodeResponse, DecideDisputeRequest, DecideDisputeResponse, EndNoticeRequest,
    EndNoticeResponse, EscalateRequest, EscalateResponse, GetArticleRequest, GetArticleResponse,
    GetCallStateRequest, GetCallStateResponse, GetComplaintRequest, GetComplaintResponse,
    GetConversationRequest, GetConversationResponse, GetDisputeRequest, GetDisputeResponse,
    GetMeasuresRequest, GetMeasuresResponse, GetServiceStateRequest, GetServiceStateResponse,
    HandOverRequest, HandOverResponse, ListCasesRequest, ListCasesResponse,
    ListConversationsRequest, ListConversationsResponse, ListOwnCasesRequest, ListOwnCasesResponse,
    MarkQualityRequest, MarkQualityResponse, OpenComplaintForRequest, OpenComplaintForResponse,
    OpenComplaintRequest, OpenComplaintResponse, OpenDisputeRequest, OpenDisputeResponse,
    PublishNoticeRequest, PublishNoticeResponse, RateArticleRequest, RateArticleResponse,
    RecordRootCauseRequest, RecordRootCauseResponse, RegisterComplaintRequest,
    RegisterComplaintResponse, ReopenComplaintRequest, ReopenComplaintResponse,
    ReplyConversationRequest, ReplyConversationResponse, RequestCallbackRequest,
    RequestCallbackResponse, SearchHelpRequest, SearchHelpResponse, SendMessageRequest,
    SendMessageResponse, SolveConversationRequest, SolveConversationResponse, StartCallRequest,
    StartCallResponse, StartConversationRequest, StartConversationResponse, SupportApi,
    SupportError, UploadFileRequest, UploadFileResponse, VerifyCallerRequest, VerifyCallerResponse,
    WatchNoticeRequest, WatchNoticeResponse, WithdrawComplaintRequest, WithdrawComplaintResponse,
    WithdrawDisputeRequest, WithdrawDisputeResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct SupportModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SupportError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SupportError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl SupportApi for SupportModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads search_help(op::SearchHelp, SearchHelpRequest) -> SearchHelpResponse;
    reads get_article(op::GetArticle, GetArticleRequest) -> GetArticleResponse;
    reads get_service_state(op::GetServiceState, GetServiceStateRequest) -> GetServiceStateResponse;
    writes rate_article(op::RateArticle, RateArticleRequest) -> RateArticleResponse;
    writes watch_notice(op::WatchNotice, WatchNoticeRequest) -> WatchNoticeResponse;
    writes start_conversation(op::StartConversation, StartConversationRequest) -> StartConversationResponse;
    writes send_message(op::SendMessage, SendMessageRequest) -> SendMessageResponse;
    writes upload_file(op::UploadFile, UploadFileRequest) -> UploadFileResponse;
    writes solve_conversation(op::SolveConversation, SolveConversationRequest) -> SolveConversationResponse;
    reads list_conversations(op::ListConversations, ListConversationsRequest) -> ListConversationsResponse;
    reads get_conversation(op::GetConversation, GetConversationRequest) -> GetConversationResponse;
    writes start_call(op::StartCall, StartCallRequest) -> StartCallResponse;
    writes request_callback(op::RequestCallback, RequestCallbackRequest) -> RequestCallbackResponse;
    reads get_call_state(op::GetCallState, GetCallStateRequest) -> GetCallStateResponse;
    writes answer_call_confirmation(op::AnswerCallConfirmation, AnswerCallConfirmationRequest) -> AnswerCallConfirmationResponse;
    writes open_complaint(op::OpenComplaint, OpenComplaintRequest) -> OpenComplaintResponse;
    writes reopen_complaint(op::ReopenComplaint, ReopenComplaintRequest) -> ReopenComplaintResponse;
    writes withdraw_complaint(op::WithdrawComplaint, WithdrawComplaintRequest) -> WithdrawComplaintResponse;
    writes answer_question(op::AnswerQuestion, AnswerQuestionRequest) -> AnswerQuestionResponse;
    reads list_own_cases(op::ListOwnCases, ListOwnCasesRequest) -> ListOwnCasesResponse;
    reads get_complaint(op::GetComplaint, GetComplaintRequest) -> GetComplaintResponse;
    reads list_cases(op::ListCases, ListCasesRequest) -> ListCasesResponse;
    reads get_measures(op::GetMeasures, GetMeasuresRequest) -> GetMeasuresResponse;
    reads get_dispute(op::GetDispute, GetDisputeRequest) -> GetDisputeResponse;
    writes open_dispute(op::OpenDispute, OpenDisputeRequest) -> OpenDisputeResponse;
    writes appeal_dispute(op::AppealDispute, AppealDisputeRequest) -> AppealDisputeResponse;
    writes withdraw_dispute(op::WithdrawDispute, WithdrawDisputeRequest) -> WithdrawDisputeResponse;
    writes answer_dispute(op::AnswerDispute, AnswerDisputeRequest) -> AnswerDisputeResponse;
    writes open_complaint_for(op::OpenComplaintFor, OpenComplaintForRequest) -> OpenComplaintForResponse;
    writes register_complaint(op::RegisterComplaint, RegisterComplaintRequest) -> RegisterComplaintResponse;
    writes reply_conversation(op::ReplyConversation, ReplyConversationRequest) -> ReplyConversationResponse;
    writes hand_over(op::HandOver, HandOverRequest) -> HandOverResponse;
    writes mark_quality(op::MarkQuality, MarkQualityRequest) -> MarkQualityResponse;
    writes verify_caller(op::VerifyCaller, VerifyCallerRequest) -> VerifyCallerResponse;
    writes check_call_code(op::CheckCallCode, CheckCallCodeRequest) -> CheckCallCodeResponse;
    writes ask_call_confirmation(op::AskCallConfirmation, AskCallConfirmationRequest) -> AskCallConfirmationResponse;
    writes answer_complaint(op::AnswerComplaint, AnswerComplaintRequest) -> AnswerComplaintResponse;
    writes escalate(op::Escalate, EscalateRequest) -> EscalateResponse;
    writes record_root_cause(op::RecordRootCause, RecordRootCauseRequest) -> RecordRootCauseResponse;
    writes decide_dispute(op::DecideDispute, DecideDisputeRequest) -> DecideDisputeResponse;
    writes publish_notice(op::PublishNotice, PublishNoticeRequest) -> PublishNoticeResponse;
    writes end_notice(op::EndNotice, EndNoticeRequest) -> EndNoticeResponse;
}
