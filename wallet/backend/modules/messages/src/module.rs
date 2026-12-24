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
    ApproveCampaignRequest, ApproveCampaignResponse, ConfirmEmailRequest, ConfirmEmailResponse,
    ConfirmReadRequest, ConfirmReadResponse, GetCampaignRequest, GetCampaignResponse,
    GetDocumentRequest, GetDocumentResponse, GetMessageRequest, GetMessageResponse,
    GetPreferencesRequest, GetPreferencesResponse, GetReportRequest, GetReportResponse,
    GetStatusRequest, GetStatusResponse, ListCampaignsRequest, ListCampaignsResponse,
    ListInboxRequest, ListInboxResponse, MarkReadRequest, MarkReadResponse, MessageApi,
    MessageError, PauseCampaignRequest, PauseCampaignResponse, PrepareCampaignRequest,
    PrepareCampaignResponse, PreviewTemplateRequest, PreviewTemplateResponse,
    RegisterPushAddressRequest, RegisterPushAddressResponse, ReportDeliveryRequest,
    ReportDeliveryResponse, ReportShownRequest, ReportShownResponse, ResumeCampaignRequest,
    ResumeCampaignResponse, SendAgainRequest, SendAgainResponse, SendRequest, SendResponse,
    SetPreferencesRequest, SetPreferencesResponse, StartTrialRequest, StartTrialResponse,
    StopCampaignRequest, StopCampaignResponse, TestTemplateRequest, TestTemplateResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct MessageModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<MessageError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<MessageError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<MessageError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl MessageApi for MessageModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    acts send(op::Send, SendRequest) -> SendResponse;
    reads list_inbox(op::ListInbox, ListInboxRequest) -> ListInboxResponse;
    reads get_message(op::GetMessage, GetMessageRequest) -> GetMessageResponse;
    writes mark_read(op::MarkRead, MarkReadRequest) -> MarkReadResponse;
    writes confirm_read(op::ConfirmRead, ConfirmReadRequest) -> ConfirmReadResponse;
    reads get_document(op::GetDocument, GetDocumentRequest) -> GetDocumentResponse;
    reads get_preferences(op::GetPreferences, GetPreferencesRequest) -> GetPreferencesResponse;
    writes set_preferences(op::SetPreferences, SetPreferencesRequest) -> SetPreferencesResponse;
    writes register_push_address(op::RegisterPushAddress, RegisterPushAddressRequest) -> RegisterPushAddressResponse;
    writes report_shown(op::ReportShown, ReportShownRequest) -> ReportShownResponse;
    writes confirm_email(op::ConfirmEmail, ConfirmEmailRequest) -> ConfirmEmailResponse;
    writes report_delivery(op::ReportDelivery, ReportDeliveryRequest) -> ReportDeliveryResponse;
    reads get_status(op::GetStatus, GetStatusRequest) -> GetStatusResponse;
    writes send_again(op::SendAgain, SendAgainRequest) -> SendAgainResponse;
    reads get_report(op::GetReport, GetReportRequest) -> GetReportResponse;
    reads preview_template(op::PreviewTemplate, PreviewTemplateRequest) -> PreviewTemplateResponse;
    acts test_template(op::TestTemplate, TestTemplateRequest) -> TestTemplateResponse;
    writes prepare_campaign(op::PrepareCampaign, PrepareCampaignRequest) -> PrepareCampaignResponse;
    writes start_trial(op::StartTrial, StartTrialRequest) -> StartTrialResponse;
    writes approve_campaign(op::ApproveCampaign, ApproveCampaignRequest) -> ApproveCampaignResponse;
    writes pause_campaign(op::PauseCampaign, PauseCampaignRequest) -> PauseCampaignResponse;
    writes resume_campaign(op::ResumeCampaign, ResumeCampaignRequest) -> ResumeCampaignResponse;
    writes stop_campaign(op::StopCampaign, StopCampaignRequest) -> StopCampaignResponse;
    reads list_campaigns(op::ListCampaigns, ListCampaignsRequest) -> ListCampaignsResponse;
    reads get_campaign(op::GetCampaign, GetCampaignRequest) -> GetCampaignResponse;
}
