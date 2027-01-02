// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the module.

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;

pub use crate::base::SupportModule;
use crate::{
    AnswerCallConfirmationRequest, AnswerCallConfirmationResponse, AnswerComplaintRequest,
    AnswerComplaintResponse, AnswerDisputeRequest, AnswerDisputeResponse, AnswerQuestionRequest,
    AnswerQuestionResponse, AppealDisputeRequest, AppealDisputeResponse,
    AskCallConfirmationRequest, AskCallConfirmationResponse, AskComplaintQuestionRequest,
    AskComplaintQuestionResponse, BookProvisionalCreditRequest, BookProvisionalCreditResponse,
    CheckCallCodeRequest, CheckCallCodeResponse, ClaimComplaintRequest, ClaimComplaintResponse,
    CloseReceiverClaimRequest, CloseReceiverClaimResponse, CompensateRequest, CompensateResponse,
    DecideClaimRequest, DecideClaimResponse, DecideDisputeRequest, DecideDisputeResponse,
    EndNoticeRequest, EndNoticeResponse, EscalateRequest, EscalateResponse, GetArticleRequest,
    GetArticleResponse, GetCallStateRequest, GetCallStateResponse, GetComplaintRequest,
    GetComplaintResponse, GetConversationRequest, GetConversationResponse,
    GetDisputeEvidenceRequest, GetDisputeEvidenceResponse, GetDisputeRequest, GetDisputeResponse,
    GetMeasuresRequest, GetMeasuresResponse, GetServiceStateRequest, GetServiceStateResponse,
    HandOverRequest, HandOverResponse, ListCasesRequest, ListCasesResponse,
    ListConversationsRequest, ListConversationsResponse, ListOwnCasesRequest, ListOwnCasesResponse,
    MarkQualityRequest, MarkQualityResponse, NameConcernedStaffRequest, NameConcernedStaffResponse,
    OpenComplaintForRequest, OpenComplaintForResponse, OpenComplaintRequest, OpenComplaintResponse,
    OpenDisputeRequest, OpenDisputeResponse, Ports, PublishNoticeRequest, PublishNoticeResponse,
    RateArticleRequest, RateArticleResponse, RecordRootCauseRequest, RecordRootCauseResponse,
    RegisterClaimRequest, RegisterClaimResponse, RegisterComplaintRequest,
    RegisterComplaintResponse, ReleaseCallCheckRequest, ReleaseCallCheckResponse,
    ReleaseFileRequest, ReleaseFileResponse, ReopenComplaintRequest, ReopenComplaintResponse,
    ReplyConversationRequest, ReplyConversationResponse, RequestCallbackRequest,
    RequestCallbackResponse, SearchHelpRequest, SearchHelpResponse, SendMessageRequest,
    SendMessageResponse, SolveConversationRequest, SolveConversationResponse, StartCallRequest,
    StartCallResponse, StartConversationRequest, StartConversationResponse, SupportApi,
    SupportError, UploadFileRequest, UploadFileResponse, VerifyCallerRequest, VerifyCallerResponse,
    WatchNoticeRequest, WatchNoticeResponse, WithdrawComplaintRequest, WithdrawComplaintResponse,
    WithdrawDisputeRequest, WithdrawDisputeResponse, op,
};

macro_rules! disputes {
    ($(reads $read:ident($read_op:ident, $read_request:ty) -> $read_answer:ty = $read_now:ident;)+
     $(writes $method:ident($op:ident, $request:ty) -> $answer:ty = $now:ident;)+) => {
        $(async fn $read(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::$read_op>,
            request: $read_request,
        ) -> Result<$read_answer, Refusal<SupportError>> {
            Ok(self.$read_now(ctx, admitted, request).await?)
        })+
        $(async fn $method(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::$op>,
            request: $request,
        ) -> Result<$answer, Refusal<SupportError>> {
            Ok(self.$now(tx, admitted, request).await?)
        })+
    };
}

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
        Ok(self
            .answer_call_confirmation_now(tx, admitted, request)
            .await?)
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

    async fn book_provisional_credit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::BookProvisionalCredit>,
        request: BookProvisionalCreditRequest,
    ) -> Result<BookProvisionalCreditResponse, Halt<SupportError>> {
        self.book_credit_now(ctx, admitted, request).await
    }

    async fn compensate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Compensate>,
        request: CompensateRequest,
    ) -> Result<CompensateResponse, Halt<SupportError>> {
        self.compensate_now(ctx, admitted, request).await
    }

    async fn get_dispute_evidence(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetDisputeEvidence>,
        request: GetDisputeEvidenceRequest,
    ) -> Result<GetDisputeEvidenceResponse, Refusal<SupportError>> {
        Ok(self.dispute_evidence_now(ctx, admitted, request).await?)
    }

    async fn release_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseFile>,
        request: ReleaseFileRequest,
    ) -> Result<ReleaseFileResponse, Refusal<SupportError>> {
        Ok(self.release_file_now(ctx, admitted, request).await?)
    }

    async fn ask_call_confirmation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AskCallConfirmation>,
        request: AskCallConfirmationRequest,
    ) -> Result<AskCallConfirmationResponse, Refusal<SupportError>> {
        Ok(self
            .ask_call_confirmation_now(tx, admitted, request)
            .await?)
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

    async fn claim_complaint(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ClaimComplaint>,
        request: ClaimComplaintRequest,
    ) -> Result<ClaimComplaintResponse, Refusal<SupportError>> {
        Ok(self.claim_now(tx, admitted, request).await?)
    }

    async fn ask_complaint_question(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AskComplaintQuestion>,
        request: AskComplaintQuestionRequest,
    ) -> Result<AskComplaintQuestionResponse, Refusal<SupportError>> {
        Ok(self.ask_question_now(tx, admitted, request).await?)
    }

    async fn name_concerned_staff(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::NameConcernedStaff>,
        request: NameConcernedStaffRequest,
    ) -> Result<NameConcernedStaffResponse, Refusal<SupportError>> {
        Ok(self.name_concerned_now(tx, admitted, request).await?)
    }

    async fn release_call_check(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReleaseCallCheck>,
        request: ReleaseCallCheckRequest,
    ) -> Result<ReleaseCallCheckResponse, Refusal<SupportError>> {
        Ok(self.release_call_check_now(tx, admitted, request).await?)
    }

    async fn open_complaint(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::OpenComplaint>,
        request: OpenComplaintRequest,
    ) -> Result<OpenComplaintResponse, Refusal<SupportError>> {
        Ok(self.open_complaint_now(tx, admitted, request).await?)
    }

    async fn open_complaint_for(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::OpenComplaintFor>,
        request: OpenComplaintForRequest,
    ) -> Result<OpenComplaintForResponse, Refusal<SupportError>> {
        Ok(self.open_complaint_for_now(tx, admitted, request).await?)
    }

    async fn register_complaint(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RegisterComplaint>,
        request: RegisterComplaintRequest,
    ) -> Result<RegisterComplaintResponse, Refusal<SupportError>> {
        Ok(self.register_complaint_now(tx, admitted, request).await?)
    }

    async fn withdraw_complaint(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::WithdrawComplaint>,
        request: WithdrawComplaintRequest,
    ) -> Result<WithdrawComplaintResponse, Refusal<SupportError>> {
        Ok(self.withdraw_complaint_now(tx, admitted, request).await?)
    }

    async fn answer_question(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AnswerQuestion>,
        request: AnswerQuestionRequest,
    ) -> Result<AnswerQuestionResponse, Refusal<SupportError>> {
        Ok(self.answer_question_now(tx, admitted, request).await?)
    }

    async fn get_complaint(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetComplaint>,
        request: GetComplaintRequest,
    ) -> Result<GetComplaintResponse, Refusal<SupportError>> {
        Ok(self.get_complaint_now(ctx, admitted, request).await?)
    }

    async fn answer_complaint(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AnswerComplaint>,
        request: AnswerComplaintRequest,
    ) -> Result<AnswerComplaintResponse, Refusal<SupportError>> {
        Ok(self.answer_complaint_now(tx, admitted, request).await?)
    }

    async fn escalate(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Escalate>,
        request: EscalateRequest,
    ) -> Result<EscalateResponse, Refusal<SupportError>> {
        Ok(self.escalate_now(tx, admitted, request).await?)
    }

    async fn record_root_cause(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RecordRootCause>,
        request: RecordRootCauseRequest,
    ) -> Result<RecordRootCauseResponse, Refusal<SupportError>> {
        Ok(self.record_root_cause_now(tx, admitted, request).await?)
    }

    async fn list_cases(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListCases>,
        request: ListCasesRequest,
    ) -> Result<ListCasesResponse, Refusal<SupportError>> {
        Ok(self.list_cases_now(ctx, admitted, request).await?)
    }

    async fn reopen_complaint(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReopenComplaint>,
        request: ReopenComplaintRequest,
    ) -> Result<ReopenComplaintResponse, Refusal<SupportError>> {
        Ok(self.reopen_complaint_now(tx, admitted, request).await?)
    }

    async fn list_own_cases(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListOwnCases>,
        request: ListOwnCasesRequest,
    ) -> Result<ListOwnCasesResponse, Refusal<SupportError>> {
        Ok(self.list_own_cases_now(ctx, admitted, request).await?)
    }

    disputes! {
        reads get_dispute(GetDispute, GetDisputeRequest) -> GetDisputeResponse = get_dispute_now;
        writes open_dispute(OpenDispute, OpenDisputeRequest) -> OpenDisputeResponse
            = open_dispute_now;
        writes appeal_dispute(AppealDispute, AppealDisputeRequest) -> AppealDisputeResponse
            = appeal_dispute_now;
        writes withdraw_dispute(WithdrawDispute, WithdrawDisputeRequest) -> WithdrawDisputeResponse
            = withdraw_dispute_now;
        writes answer_dispute(AnswerDispute, AnswerDisputeRequest) -> AnswerDisputeResponse
            = answer_dispute_now;
        writes decide_dispute(DecideDispute, DecideDisputeRequest) -> DecideDisputeResponse
            = decide_dispute_now;
        writes register_claim(RegisterClaim, RegisterClaimRequest) -> RegisterClaimResponse
            = register_claim_now;
        writes decide_claim(DecideClaim, DecideClaimRequest) -> DecideClaimResponse
            = decide_claim_now;
        writes close_receiver_claim(CloseReceiverClaim, CloseReceiverClaimRequest)
            -> CloseReceiverClaimResponse = close_receiver_claim_now;
    }
}
