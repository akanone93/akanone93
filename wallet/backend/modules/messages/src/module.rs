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
use tokio::sync::Mutex;

use crate::{
    ApproveCampaignRequest, ApproveCampaignResponse, Book, ConfirmEmailRequest,
    ConfirmEmailResponse, ConfirmReadRequest, ConfirmReadResponse, Documents, GetCampaignRequest,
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
    /// Connections for counts that a refusal must not take back.
    pub(crate) counter: Option<Mutex<Context>>,
    pub(crate) documents: Option<Arc<dyn Documents>>,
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
            counter: None,
            documents: None,
        }
    }

    /// With the files of documents; without them a document is `WLT-2257`.
    #[must_use]
    pub fn with_documents(mut self, documents: Arc<dyn Documents>) -> Self {
        self.documents = Some(documents);
        self
    }

    /// With connections of its own for the tries of an email code; without them
    /// `message.ConfirmEmail` is refused.
    #[must_use]
    pub fn with_counter(mut self, context: Context) -> Self {
        self.counter = Some(Mutex::new(context));
        self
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

            async fn set_preferences(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::SetPreferences>,
                request: SetPreferencesRequest,
            ) -> Result<SetPreferencesResponse, Refusal<MessageError>> {
                Ok(self.choose(tx, admitted, &request).await?)
            }

            async fn register_push_address(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::RegisterPushAddress>,
                request: RegisterPushAddressRequest,
            ) -> Result<RegisterPushAddressResponse, Refusal<MessageError>> {
                Ok(self.register(tx, admitted, &request).await?)
            }

            async fn confirm_email(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ConfirmEmail>,
                request: ConfirmEmailRequest,
            ) -> Result<ConfirmEmailResponse, Refusal<MessageError>> {
                Ok(self.confirm(tx, admitted, &request).await?)
            }

            async fn get_preferences(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::GetPreferences>,
                _: GetPreferencesRequest,
            ) -> Result<GetPreferencesResponse, Refusal<MessageError>> {
                Ok(self.preferences(ctx, admitted.principal().party()).await?)
            }

            async fn list_inbox(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::ListInbox>,
                request: ListInboxRequest,
            ) -> Result<ListInboxResponse, Refusal<MessageError>> {
                Ok(self.inbox(ctx, admitted.principal().party(), &request).await?)
            }

            async fn get_message(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::GetMessage>,
                request: GetMessageRequest,
            ) -> Result<GetMessageResponse, Refusal<MessageError>> {
                Ok(self.one(ctx, admitted.principal().party(), &request).await?)
            }

            async fn get_document(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::GetDocument>,
                request: GetDocumentRequest,
            ) -> Result<GetDocumentResponse, Refusal<MessageError>> {
                Ok(self.document(ctx, admitted, &request).await?)
            }

            async fn get_status(
                &self,
                ctx: &mut Context,
                _: &Admitted<op::GetStatus>,
                request: GetStatusRequest,
            ) -> Result<GetStatusResponse, Refusal<MessageError>> {
                Ok(self.status(ctx, &request).await?)
            }

            async fn mark_read(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::MarkRead>,
                request: MarkReadRequest,
            ) -> Result<MarkReadResponse, Refusal<MessageError>> {
                Ok(self.read_marked(tx, admitted, &request).await?)
            }

            async fn confirm_read(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ConfirmRead>,
                request: ConfirmReadRequest,
            ) -> Result<ConfirmReadResponse, Refusal<MessageError>> {
                Ok(self.confirmed(tx, admitted, &request).await?)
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
