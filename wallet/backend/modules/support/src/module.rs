// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One of a later part (complaints and disputes) answers
//! `FeatureDisabled`: its line leaves the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use core::fmt;
use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::{Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{Clock, Random};

use crate::fault::Fault;
use crate::seal::Keys;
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
    OpenComplaintRequest, OpenComplaintResponse, OpenDisputeRequest, OpenDisputeResponse, Ports,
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
pub struct SupportModule<P> {
    pub(crate) ports: Arc<P>,
    pub(crate) keys: Keys,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
}

impl<P> fmt::Debug for SupportModule<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SupportModule")
    }
}

/// Why work of the program did not get done; it is tried again.
#[derive(Debug)]
pub struct SweepFailed(Refusal<SupportError>);

impl fmt::Display for SweepFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "support work failed: {:?}", self.0)
    }
}

impl core::error::Error for SweepFailed {}

impl From<Fault> for SweepFailed {
    fn from(fault: Fault) -> Self {
        Self(fault.into())
    }
}

impl<P: Ports> SupportModule<P> {
    /// The module with what it needs from other parts.
    #[must_use]
    pub fn new(ports: Arc<P>, keys: Keys, clock: Arc<dyn Clock>, random: Arc<dyn Random>) -> Self {
        Self {
            ports,
            keys,
            clock,
            random,
        }
    }

    /// A random ID of a row in the form of a UUID of version 4.
    pub(crate) fn new_row(&self) -> RowId {
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        let number = u128::from_be_bytes(bytes);
        let number = number & !(0xf << 76) | (0x4 << 76);
        let number = number & !(0x3 << 62) | (0x2 << 62);
        RowId::new(number.to_be_bytes())
    }
}

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SupportError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SupportError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl<P: Ports> SupportApi for SupportModule<P> {
            type Store = DbStore;

    async fn search_help(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SearchHelp>,
        request: SearchHelpRequest,
    ) -> Result<SearchHelpResponse, Refusal<SupportError>> {
        Ok(self.search_help_now(ctx, admitted, request).await?)
    }

    async fn get_article(
        &self,
        _: &mut Context,
        admitted: &Admitted<op::GetArticle>,
        request: GetArticleRequest,
    ) -> Result<GetArticleResponse, Refusal<SupportError>> {
        Ok(self.get_article_now(admitted, request).await?)
    }

    async fn rate_article(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RateArticle>,
        request: RateArticleRequest,
    ) -> Result<RateArticleResponse, Refusal<SupportError>> {
        Ok(self.rate_article_now(tx, admitted, request).await?)
    }

    async fn start_conversation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StartConversation>,
        request: StartConversationRequest,
    ) -> Result<StartConversationResponse, Refusal<SupportError>> {
        Ok(self.start_conversation_now(tx, admitted, request).await?)
    }

    async fn send_message(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SendMessage>,
        request: SendMessageRequest,
    ) -> Result<SendMessageResponse, Refusal<SupportError>> {
        Ok(self.send_message_now(tx, admitted, request).await?)
    }

    async fn upload_file(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::UploadFile>,
        request: UploadFileRequest,
    ) -> Result<UploadFileResponse, Refusal<SupportError>> {
        Ok(self.upload_file_now(tx, admitted, request).await?)
    }

    async fn solve_conversation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SolveConversation>,
        request: SolveConversationRequest,
    ) -> Result<SolveConversationResponse, Refusal<SupportError>> {
        Ok(self.solve_conversation_now(tx, admitted, request).await?)
    }

    async fn list_conversations(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListConversations>,
        request: ListConversationsRequest,
    ) -> Result<ListConversationsResponse, Refusal<SupportError>> {
        Ok(self.list_conversations_now(ctx, admitted, request).await?)
    }

    async fn get_conversation(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetConversation>,
        request: GetConversationRequest,
    ) -> Result<GetConversationResponse, Refusal<SupportError>> {
        Ok(self.get_conversation_now(ctx, admitted, request).await?)
    }

    async fn reply_conversation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReplyConversation>,
        request: ReplyConversationRequest,
    ) -> Result<ReplyConversationResponse, Refusal<SupportError>> {
        Ok(self.reply_conversation_now(tx, admitted, request).await?)
    }

    async fn hand_over(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::HandOver>,
        request: HandOverRequest,
    ) -> Result<HandOverResponse, Refusal<SupportError>> {
        Ok(self.hand_over_now(tx, admitted, request).await?)
    }

    async fn start_call(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StartCall>,
        request: StartCallRequest,
    ) -> Result<StartCallResponse, Refusal<SupportError>> {
        Ok(self.start_call_now(tx, admitted, request).await?)
    }

    async fn request_callback(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RequestCallback>,
        request: RequestCallbackRequest,
    ) -> Result<RequestCallbackResponse, Refusal<SupportError>> {
        Ok(self.request_callback_now(tx, admitted, request).await?)
    }

    async fn get_call_state(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCallState>,
        request: GetCallStateRequest,
    ) -> Result<GetCallStateResponse, Refusal<SupportError>> {
        Ok(self.get_call_state_now(ctx, admitted, request).await?)
    }

    async fn answer_call_confirmation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AnswerCallConfirmation>,
        request: AnswerCallConfirmationRequest,
    ) -> Result<AnswerCallConfirmationResponse, Refusal<SupportError>> {
        Ok(self.answer_call_confirmation_now(tx, admitted, request).await?)
    }

    async fn verify_caller(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::VerifyCaller>,
        request: VerifyCallerRequest,
    ) -> Result<VerifyCallerResponse, Refusal<SupportError>> {
        Ok(self.verify_caller_now(tx, admitted, request).await?)
    }

    async fn check_call_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckCallCode>,
        request: CheckCallCodeRequest,
    ) -> Result<CheckCallCodeResponse, Halt<SupportError>> {
        self.check_call_code_now(ctx, admitted, request).await
    }

    async fn ask_call_confirmation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AskCallConfirmation>,
        request: AskCallConfirmationRequest,
    ) -> Result<AskCallConfirmationResponse, Refusal<SupportError>> {
        Ok(self.ask_call_confirmation_now(tx, admitted, request).await?)
    }

    async fn get_service_state(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetServiceState>,
        request: GetServiceStateRequest,
    ) -> Result<GetServiceStateResponse, Refusal<SupportError>> {
        Ok(self.get_service_state_now(ctx, admitted, request).await?)
    }

    async fn watch_notice(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::WatchNotice>,
        request: WatchNoticeRequest,
    ) -> Result<WatchNoticeResponse, Refusal<SupportError>> {
        Ok(self.watch_notice_now(tx, admitted, request).await?)
    }

    async fn get_measures(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetMeasures>,
        request: GetMeasuresRequest,
    ) -> Result<GetMeasuresResponse, Refusal<SupportError>> {
        Ok(self.get_measures_now(ctx, admitted, request).await?)
    }

    async fn mark_quality(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::MarkQuality>,
        request: MarkQualityRequest,
    ) -> Result<MarkQualityResponse, Refusal<SupportError>> {
        Ok(self.mark_quality_now(tx, admitted, request).await?)
    }

    async fn publish_notice(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PublishNotice>,
        request: PublishNoticeRequest,
    ) -> Result<PublishNoticeResponse, Refusal<SupportError>> {
        Ok(self.publish_notice_now(tx, admitted, request).await?)
    }

    async fn end_notice(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EndNotice>,
        request: EndNoticeRequest,
    ) -> Result<EndNoticeResponse, Refusal<SupportError>> {
        Ok(self.end_notice_now(tx, admitted, request).await?)
    }

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    writes open_complaint(op::OpenComplaint, OpenComplaintRequest) -> OpenComplaintResponse;
    writes reopen_complaint(op::ReopenComplaint, ReopenComplaintRequest) -> ReopenComplaintResponse;
    writes withdraw_complaint(op::WithdrawComplaint, WithdrawComplaintRequest) -> WithdrawComplaintResponse;
    writes answer_question(op::AnswerQuestion, AnswerQuestionRequest) -> AnswerQuestionResponse;
    reads list_own_cases(op::ListOwnCases, ListOwnCasesRequest) -> ListOwnCasesResponse;
    reads get_complaint(op::GetComplaint, GetComplaintRequest) -> GetComplaintResponse;
    reads list_cases(op::ListCases, ListCasesRequest) -> ListCasesResponse;
    reads get_dispute(op::GetDispute, GetDisputeRequest) -> GetDisputeResponse;
    writes open_dispute(op::OpenDispute, OpenDisputeRequest) -> OpenDisputeResponse;
    writes appeal_dispute(op::AppealDispute, AppealDisputeRequest) -> AppealDisputeResponse;
    writes withdraw_dispute(op::WithdrawDispute, WithdrawDisputeRequest) -> WithdrawDisputeResponse;
    writes answer_dispute(op::AnswerDispute, AnswerDisputeRequest) -> AnswerDisputeResponse;
    writes open_complaint_for(op::OpenComplaintFor, OpenComplaintForRequest) -> OpenComplaintForResponse;
    writes register_complaint(op::RegisterComplaint, RegisterComplaintRequest) -> RegisterComplaintResponse;
    writes answer_complaint(op::AnswerComplaint, AnswerComplaintRequest) -> AnswerComplaintResponse;
    writes escalate(op::Escalate, EscalateRequest) -> EscalateResponse;
    writes record_root_cause(op::RecordRootCause, RecordRootCauseRequest) -> RecordRootCauseResponse;
    writes decide_dispute(op::DecideDispute, DecideDisputeRequest) -> DecideDisputeResponse;
}
