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
use kit_ids::{Clock, Random};
use std::sync::Arc;

use crate::{
    ApproveCampaignRequest, ApproveCampaignResponse, Book, ConfirmEmailRequest,
    ConfirmEmailResponse, ConfirmReadRequest, ConfirmReadResponse, GetCampaignRequest,
    GetCampaignResponse, GetDocumentRequest, GetDocumentResponse, GetMessageRequest,
    GetMessageResponse, GetPreferencesRequest, GetPreferencesResponse, GetReportRequest,
    GetReportResponse, GetStatusRequest, GetStatusResponse, Keys, ListCampaignsRequest,
    ListCampaignsResponse, ListInboxRequest, ListInboxResponse, MarkReadRequest, MarkReadResponse,
    MessageApi, MessageError, PauseCampaignRequest, PauseCampaignResponse, People,
    PrepareCampaignRequest, PrepareCampaignResponse, PreviewTemplateRequest,
    PreviewTemplateResponse, Provider, RegisterPushAddressRequest, RegisterPushAddressResponse,
    ReportDeliveryRequest, ReportDeliveryResponse, ReportShownRequest, ReportShownResponse,
    ResumeCampaignRequest, ResumeCampaignResponse, SendAgainRequest, SendAgainResponse,
    SendRequest, SendResponse, SetPreferencesRequest, SetPreferencesResponse, StartTrialRequest,
    StartTrialResponse, StopCampaignRequest, StopCampaignResponse, TestTemplateRequest,
    TestTemplateResponse, op,
};

/// The module over its database.
pub struct MessageModule {
    pub(crate) book: Arc<dyn Book>,
    pub(crate) people: Arc<dyn People>,
    pub(crate) keys: Keys,
    pub(crate) providers: Vec<Arc<dyn Provider>>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
}

impl core::fmt::Debug for MessageModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("MessageModule")
    }
}

impl MessageModule {
    /// The module with what it needs from other parts.
    #[must_use]
    pub fn new(
        book: Arc<dyn Book>,
        people: Arc<dyn People>,
        keys: Keys,
        providers: Vec<Arc<dyn Provider>>,
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
    ) -> Self {
        Self {
            book,
            people,
            keys,
            providers,
            clock,
            random,
        }
    }
}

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

            async fn send(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::Send>,
                request: SendRequest,
            ) -> Result<SendResponse, Halt<MessageError>> {
                if request.number.is_some() || request.code.is_some() {
                    return self.code(ctx, admitted, &request).await;
                }
                Ok(self.asked(ctx, admitted, &request).await?)
            }

            async fn report_shown(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ReportShown>,
                request: ReportShownRequest,
            ) -> Result<ReportShownResponse, Refusal<MessageError>> {
                Ok(self.shown(tx, admitted, &request).await?)
            }

            async fn report_delivery(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ReportDelivery>,
                request: ReportDeliveryRequest,
            ) -> Result<ReportDeliveryResponse, Refusal<MessageError>> {
                Ok(self.receipt(tx, admitted, &request).await?)
            }

            async fn preview_template(
                &self,
                _: &mut Context,
                _: &Admitted<op::PreviewTemplate>,
                request: PreviewTemplateRequest,
            ) -> Result<PreviewTemplateResponse, Refusal<MessageError>> {
                Ok(self.preview(&request).await?)
            }

            async fn test_template(
                &self,
                _: &mut Context,
                admitted: &Admitted<op::TestTemplate>,
                request: TestTemplateRequest,
            ) -> Result<TestTemplateResponse, Halt<MessageError>> {
                Ok(self.test(admitted, &request).await?)
            }

            async fn send_again(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::SendAgain>,
                request: SendAgainRequest,
            ) -> Result<SendAgainResponse, Refusal<MessageError>> {
                Ok(self.again(tx, admitted, &request).await?)
            }
        }
    };
}

operations! {
    reads list_inbox(op::ListInbox, ListInboxRequest) -> ListInboxResponse;
    reads get_message(op::GetMessage, GetMessageRequest) -> GetMessageResponse;
    writes mark_read(op::MarkRead, MarkReadRequest) -> MarkReadResponse;
    writes confirm_read(op::ConfirmRead, ConfirmReadRequest) -> ConfirmReadResponse;
    reads get_document(op::GetDocument, GetDocumentRequest) -> GetDocumentResponse;
    reads get_preferences(op::GetPreferences, GetPreferencesRequest) -> GetPreferencesResponse;
    writes set_preferences(op::SetPreferences, SetPreferencesRequest) -> SetPreferencesResponse;
    writes register_push_address(op::RegisterPushAddress, RegisterPushAddressRequest) -> RegisterPushAddressResponse;
    writes confirm_email(op::ConfirmEmail, ConfirmEmailRequest) -> ConfirmEmailResponse;
    reads get_status(op::GetStatus, GetStatusRequest) -> GetStatusResponse;
    reads get_report(op::GetReport, GetReportRequest) -> GetReportResponse;
    writes prepare_campaign(op::PrepareCampaign, PrepareCampaignRequest) -> PrepareCampaignResponse;
    writes start_trial(op::StartTrial, StartTrialRequest) -> StartTrialResponse;
    writes approve_campaign(op::ApproveCampaign, ApproveCampaignRequest) -> ApproveCampaignResponse;
    writes pause_campaign(op::PauseCampaign, PauseCampaignRequest) -> PauseCampaignResponse;
    writes resume_campaign(op::ResumeCampaign, ResumeCampaignRequest) -> ResumeCampaignResponse;
    writes stop_campaign(op::StopCampaign, StopCampaignRequest) -> StopCampaignResponse;
    reads list_campaigns(op::ListCampaigns, ListCampaignsRequest) -> ListCampaignsResponse;
    reads get_campaign(op::GetCampaign, GetCampaignRequest) -> GetCampaignResponse;
}
