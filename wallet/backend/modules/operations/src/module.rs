// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use std::sync::{Arc, Mutex};

use kit_contract::Principal;

use kit_contract::NoError;
use kit_contract::shared::queue::{
    PutRequest, PutResponse, StaffQueue, WithdrawRequest, WithdrawResponse, op as queue,
};

use kit_db::{Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{Clock, Random};

use crate::fault::{halt, queue_refusal, refusal};
use crate::once::Once;
use crate::peers::Peers;
use crate::tick::Pending;
use crate::{
    AcknowledgeShiftNoteRequest, AcknowledgeShiftNoteResponse, ApproveActionRequest,
    ApproveActionResponse, ApproveAdjustmentRequest, ApproveAdjustmentResponse, ApproveBulkRequest,
    ApproveBulkResponse, ApproveDecisionRequest, ApproveDecisionResponse, ClaimItemRequest,
    ClaimItemResponse, CloseCustomerRequest, CloseCustomerResponse, CommentItemRequest,
    CommentItemResponse, ConfirmPresenceRequest, ConfirmPresenceResponse, DecideItemRequest,
    DecideItemResponse, DeclareStaffLinkRequest, DeclareStaffLinkResponse, DownloadExportRequest,
    DownloadExportResponse, EndFilterRequest, EndFilterResponse, EnterAmountRequest,
    EnterAmountResponse, EscalateItemRequest, EscalateItemResponse, GetAdjustmentRequest,
    GetAdjustmentResponse, GetBulkRequest, GetBulkResponse, GetCustomerSectionRequest,
    GetCustomerSectionResponse, GetDayRequest, GetDayResponse, GetExportRequest, GetExportResponse,
    GetItemRequest, GetItemResponse, GetQueueStatsRequest, GetQueueStatsResponse,
    GetSystemStateRequest, GetSystemStateResponse, HandOverItemRequest, HandOverItemResponse,
    LinkItemsRequest, LinkItemsResponse, ListAdjustmentsRequest, ListAdjustmentsResponse,
    ListAuditRequest, ListAuditResponse, ListBulkRequest, ListBulkResponse, ListExportsRequest,
    ListExportsResponse, ListFiltersRequest, ListFiltersResponse, ListQueueRequest,
    ListQueueResponse, ListViewsRequest, ListViewsResponse, OpenCustomerRequest,
    OpenCustomerResponse, OpsApi, OpsError, PrepareActionRequest, PrepareActionResponse,
    PrepareAdjustmentRequest, PrepareAdjustmentResponse, PrepareBulkRequest, PrepareBulkResponse,
    PublishAnnouncementRequest, PublishAnnouncementResponse, PutFilterRequest, PutFilterResponse,
    RejectActionRequest, RejectActionResponse, RejectAdjustmentRequest, RejectAdjustmentResponse,
    ReleaseItemRequest, ReleaseItemResponse, RepeatJobRequest, RepeatJobResponse,
    RequestExportRequest, RequestExportResponse, ReturnItemRequest, ReturnItemResponse,
    RevealValueRequest, RevealValueResponse, SearchCustomersRequest, SearchCustomersResponse,
    SignChecklistRequest, SignChecklistResponse, StopJobRequest, StopJobResponse, TakeNextRequest,
    TakeNextResponse, VerifyAuditRequest, VerifyAuditResponse, WithdrawAdjustmentRequest,
    WithdrawAdjustmentResponse, WriteShiftNoteRequest, WriteShiftNoteResponse, op,
};

/// The module over its database.
pub struct OpsModule<P> {
    pub(crate) peers: Arc<P>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    /// Calls that got no answer, with the pass under which they were made. They are lost
    /// with the program; a repeat of a person then carries them out.
    pub(crate) pending: Mutex<Vec<(Principal, Pending)>>,
}

impl<P> core::fmt::Debug for OpsModule<P> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OpsModule").finish_non_exhaustive()
    }
}

impl<P: Peers> OpsModule<P> {
    /// The module over the parts it asks, its clock and its source of random values.
    pub fn new(peers: Arc<P>, clock: Arc<dyn Clock>, random: Arc<dyn Random>) -> Self {
        Self {
            peers,
            clock,
            random,
            pending: Mutex::new(Vec::new()),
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
        ) -> Result<$answer, Refusal<OpsError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<OpsError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<OpsError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl<P: Peers> OpsApi for OpsModule<P> {
            type Store = DbStore;

            async fn claim_item(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ClaimItem>,
                request: ClaimItemRequest,
            ) -> Result<ClaimItemResponse, Halt<OpsError>> {
                let pass = admitted.principal();
                let once = Once::of(&*self.peers, admitted, &request).map_err(halt)?;
                self.claim(context, pass, &request.item_id, once).await.map_err(halt)
            }

            async fn take_next(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::TakeNext>,
                request: TakeNextRequest,
            ) -> Result<TakeNextResponse, Halt<OpsError>> {
                let pass = admitted.principal();
                let kind = request.kind.as_ref();
                let once = Once::of(&*self.peers, admitted, &request).map_err(halt)?;
                self.next_item(context, pass, kind, once).await.map_err(halt)
            }

            async fn search_customers(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::SearchCustomers>,
                request: SearchCustomersRequest,
            ) -> Result<SearchCustomersResponse, Halt<OpsError>> {
                let id = RowId::new(kit_ids::AuditEntryId::new(&*self.clock, &*self.random).to_bytes());
                self.search(context, id, admitted, request).await.map_err(halt)
            }

            async fn list_audit(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ListAudit>,
                request: ListAuditRequest,
            ) -> Result<ListAuditResponse, Refusal<OpsError>> {
                self.audit_list(context, admitted, request).await.map_err(refusal)
            }

            async fn verify_audit(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::VerifyAudit>,
                request: VerifyAuditRequest,
            ) -> Result<VerifyAuditResponse, Refusal<OpsError>> {
                self.audit_verify(context, admitted, request).await.map_err(refusal)
            }

            async fn open_customer(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::OpenCustomer>,
                request: OpenCustomerRequest,
            ) -> Result<OpenCustomerResponse, Halt<OpsError>> {
                self.open_view(context, admitted, request).await.map_err(halt)
            }

            async fn get_customer_section(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::GetCustomerSection>,
                request: GetCustomerSectionRequest,
            ) -> Result<GetCustomerSectionResponse, Halt<OpsError>> {
                self.view_section(context, admitted, request).await.map_err(halt)
            }

            async fn reveal_value(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::RevealValue>,
                request: RevealValueRequest,
            ) -> Result<RevealValueResponse, Halt<OpsError>> {
                self.reveal_one(context, admitted, request).await.map_err(halt)
            }

            async fn close_customer(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::CloseCustomer>,
                request: CloseCustomerRequest,
            ) -> Result<CloseCustomerResponse, Refusal<OpsError>> {
                self.close_view(tx, admitted, request).await.map_err(refusal)
            }

            async fn list_views(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ListViews>,
                request: ListViewsRequest,
            ) -> Result<ListViewsResponse, Refusal<OpsError>> {
                self.own_views(context, admitted, request).await.map_err(refusal)
            }

            async fn prepare_action(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::PrepareAction>,
                request: PrepareActionRequest,
            ) -> Result<PrepareActionResponse, Halt<OpsError>> {
                self.prepare(context, admitted, request).await.map_err(halt)
            }

            async fn reject_action(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::RejectAction>,
                request: RejectActionRequest,
            ) -> Result<RejectActionResponse, Halt<OpsError>> {
                self.reject(context, admitted, request).await.map_err(halt)
            }

            async fn approve_action(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ApproveAction>,
                request: ApproveActionRequest,
            ) -> Result<ApproveActionResponse, Halt<OpsError>> {
                self.approve(context, admitted, request).await.map_err(halt)
            }

            async fn release_item(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ReleaseItem>,
                request: ReleaseItemRequest,
            ) -> Result<ReleaseItemResponse, Refusal<OpsError>> {
                self.release(tx, admitted, request).await.map_err(refusal)
            }

            async fn hand_over_item(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::HandOverItem>,
                request: HandOverItemRequest,
            ) -> Result<HandOverItemResponse, Refusal<OpsError>> {
                self.hand_over(tx, admitted, request).await.map_err(refusal)
            }

            async fn escalate_item(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::EscalateItem>,
                request: EscalateItemRequest,
            ) -> Result<EscalateItemResponse, Refusal<OpsError>> {
                self.escalate(tx, admitted, request).await.map_err(refusal)
            }

            async fn comment_item(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::CommentItem>,
                request: CommentItemRequest,
            ) -> Result<CommentItemResponse, Refusal<OpsError>> {
                self.comment(tx, admitted, request).await.map_err(refusal)
            }

            async fn link_items(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::LinkItems>,
                request: LinkItemsRequest,
            ) -> Result<LinkItemsResponse, Refusal<OpsError>> {
                self.link(tx, admitted, request).await.map_err(refusal)
            }

            async fn list_queue(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ListQueue>,
                request: ListQueueRequest,
            ) -> Result<ListQueueResponse, Refusal<OpsError>> {
                self.list(context, admitted, request).await.map_err(refusal)
            }

            async fn get_item(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::GetItem>,
                request: GetItemRequest,
            ) -> Result<GetItemResponse, Refusal<OpsError>> {
                self.get(context, admitted, request).await.map_err(refusal)
            }

            async fn decide_item(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::DecideItem>,
                request: DecideItemRequest,
            ) -> Result<DecideItemResponse, Halt<OpsError>> {
                self.decide(context, admitted, request).await.map_err(halt)
            }

            async fn approve_decision(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ApproveDecision>,
                request: ApproveDecisionRequest,
            ) -> Result<ApproveDecisionResponse, Halt<OpsError>> {
                self.approve_proposal(context, admitted, request).await.map_err(halt)
            }

            async fn return_item(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ReturnItem>,
                request: ReturnItemRequest,
            ) -> Result<ReturnItemResponse, Refusal<OpsError>> {
                self.give_back(tx, admitted, request).await.map_err(refusal)
            }

            async fn get_queue_stats(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::GetQueueStats>,
                request: GetQueueStatsRequest,
            ) -> Result<GetQueueStatsResponse, Refusal<OpsError>> {
                self.stats(context, admitted, request).await.map_err(refusal)
            }

            async fn list_adjustments(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ListAdjustments>,
                request: ListAdjustmentsRequest,
            ) -> Result<ListAdjustmentsResponse, Refusal<OpsError>> {
                self.adjustment_list(context, admitted, request).await.map_err(refusal)
            }

            async fn get_adjustment(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::GetAdjustment>,
                request: GetAdjustmentRequest,
            ) -> Result<GetAdjustmentResponse, Refusal<OpsError>> {
                self.adjustment_get(context, admitted, request).await.map_err(refusal)
            }

            async fn prepare_adjustment(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::PrepareAdjustment>,
                request: PrepareAdjustmentRequest,
            ) -> Result<PrepareAdjustmentResponse, Halt<OpsError>> {
                self.adjustment_prepare(context, admitted, request).await.map_err(halt)
            }

            async fn withdraw_adjustment(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::WithdrawAdjustment>,
                request: WithdrawAdjustmentRequest,
            ) -> Result<WithdrawAdjustmentResponse, Refusal<OpsError>> {
                self.adjustment_withdraw(tx, admitted, request).await.map_err(refusal)
            }

            async fn enter_amount(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::EnterAmount>,
                request: EnterAmountRequest,
            ) -> Result<EnterAmountResponse, Refusal<OpsError>> {
                self.adjustment_enter(tx, admitted, request).await.map_err(refusal)
            }

            async fn approve_adjustment(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::ApproveAdjustment>,
                request: ApproveAdjustmentRequest,
            ) -> Result<ApproveAdjustmentResponse, Halt<OpsError>> {
                self.adjustment_approve(context, admitted, request).await.map_err(halt)
            }

            async fn reject_adjustment(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::RejectAdjustment>,
                request: RejectAdjustmentRequest,
            ) -> Result<RejectAdjustmentResponse, Refusal<OpsError>> {
                self.adjustment_reject(tx, admitted, request).await.map_err(refusal)
            }

            async fn repeat_job(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::RepeatJob>,
                request: RepeatJobRequest,
            ) -> Result<RepeatJobResponse, Halt<OpsError>> {
                let what = ("ops.RepeatJob", false);
                self.steer(context, admitted, what, &request.job_id, &request.reason)
                    .await?;
                Ok(RepeatJobResponse {
                    job_id: request.job_id,
                })
            }

            async fn stop_job(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::StopJob>,
                request: StopJobRequest,
            ) -> Result<StopJobResponse, Halt<OpsError>> {
                let what = ("ops.StopJob", true);
                self.steer(context, admitted, what, &request.job_id, &request.reason)
                    .await?;
                Ok(StopJobResponse {
                    job_id: request.job_id,
                })
            }

            async fn get_system_state(
                &self,
                context: &mut Context,
                admitted: &Admitted<op::GetSystemState>,
                request: GetSystemStateRequest,
            ) -> Result<GetSystemStateResponse, Refusal<OpsError>> {
                self.system_state(context, admitted, request).await.map_err(refusal)
            }

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    writes confirm_presence(op::ConfirmPresence, ConfirmPresenceRequest) -> ConfirmPresenceResponse;
    reads list_exports(op::ListExports, ListExportsRequest) -> ListExportsResponse;
    reads get_export(op::GetExport, GetExportRequest) -> GetExportResponse;
    acts request_export(op::RequestExport, RequestExportRequest) -> RequestExportResponse;
    writes download_export(op::DownloadExport, DownloadExportRequest) -> DownloadExportResponse;
    reads list_bulk(op::ListBulk, ListBulkRequest) -> ListBulkResponse;
    reads get_bulk(op::GetBulk, GetBulkRequest) -> GetBulkResponse;
    acts prepare_bulk(op::PrepareBulk, PrepareBulkRequest) -> PrepareBulkResponse;
    acts approve_bulk(op::ApproveBulk, ApproveBulkRequest) -> ApproveBulkResponse;
    writes sign_checklist(op::SignChecklist, SignChecklistRequest) -> SignChecklistResponse;
    writes write_shift_note(op::WriteShiftNote, WriteShiftNoteRequest) -> WriteShiftNoteResponse;
    writes acknowledge_shift_note(op::AcknowledgeShiftNote, AcknowledgeShiftNoteRequest) -> AcknowledgeShiftNoteResponse;
    writes publish_announcement(op::PublishAnnouncement, PublishAnnouncementRequest) -> PublishAnnouncementResponse;
    writes declare_staff_link(op::DeclareStaffLink, DeclareStaffLinkRequest) -> DeclareStaffLinkResponse;
    reads get_day(op::GetDay, GetDayRequest) -> GetDayResponse;
    reads list_filters(op::ListFilters, ListFiltersRequest) -> ListFiltersResponse;
    writes put_filter(op::PutFilter, PutFilterRequest) -> PutFilterResponse;
    writes end_filter(op::EndFilter, EndFilterRequest) -> EndFilterResponse;
}

impl<P: Peers> StaffQueue for OpsModule<P> {
    type Store = DbStore;

    async fn put(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<queue::Put>,
        request: PutRequest,
    ) -> Result<PutResponse, Refusal<NoError>> {
        let done = self.put_item(tx, admitted, request).await;
        done.map(|()| PutResponse {})
            .map_err(|fault| queue_refusal(&fault))
    }

    async fn withdraw(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<queue::Withdraw>,
        request: WithdrawRequest,
    ) -> Result<WithdrawResponse, Refusal<NoError>> {
        let done = self.withdraw_item(tx, admitted, request).await;
        done.map(|()| WithdrawResponse {})
            .map_err(|fault| queue_refusal(&fault))
    }
}
