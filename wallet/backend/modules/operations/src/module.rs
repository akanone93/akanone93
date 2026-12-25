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

use crate::entry::Entry;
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
    /// Entries of refusals whose transaction was rolled back.
    pub(crate) unwritten: Mutex<Vec<Entry>>,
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
            unwritten: Mutex::new(Vec::new()),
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

macro_rules! forward {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty = $to:ident) => {
        async fn $method(
            &self,
            context: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<OpsError>> {
            self.$to(context, admitted, request).await.map_err(refusal)
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty = $to:ident) => {
        async fn $method(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<OpsError>> {
            self.$to(tx, admitted, request).await.map_err(refusal)
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty = $to:ident) => {
        async fn $method(
            &self,
            context: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Halt<OpsError>> {
            self.$to(context, admitted, request).await.map_err(halt)
        }
    };
}

/// An operation with a function behind it, and one that is not built yet.
macro_rules! entry {
    ($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty = $to:ident) => {
        forward!($effect $method($op, $request) -> $answer = $to);
    };
    ($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        unbuilt!($effect $method($op, $request) -> $answer);
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty $(= $to:ident)?;)+) => {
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

            $(entry!($effect $method($op, $request) -> $answer $(= $to)?);)+
        }
    };
}

operations! {
    reads list_audit(op::ListAudit, ListAuditRequest) -> ListAuditResponse = audit_list;
    reads verify_audit(op::VerifyAudit, VerifyAuditRequest) -> VerifyAuditResponse = audit_verify;
    acts open_customer(op::OpenCustomer, OpenCustomerRequest) -> OpenCustomerResponse = open_view;
    acts get_customer_section(op::GetCustomerSection, GetCustomerSectionRequest) -> GetCustomerSectionResponse = view_section;
    acts reveal_value(op::RevealValue, RevealValueRequest) -> RevealValueResponse = reveal_one;
    writes close_customer(op::CloseCustomer, CloseCustomerRequest) -> CloseCustomerResponse = close_view;
    reads list_views(op::ListViews, ListViewsRequest) -> ListViewsResponse = own_views;
    acts prepare_action(op::PrepareAction, PrepareActionRequest) -> PrepareActionResponse = prepare;
    acts reject_action(op::RejectAction, RejectActionRequest) -> RejectActionResponse = reject;
    acts approve_action(op::ApproveAction, ApproveActionRequest) -> ApproveActionResponse = approve;
    writes release_item(op::ReleaseItem, ReleaseItemRequest) -> ReleaseItemResponse = release;
    writes hand_over_item(op::HandOverItem, HandOverItemRequest) -> HandOverItemResponse = hand_over;
    writes escalate_item(op::EscalateItem, EscalateItemRequest) -> EscalateItemResponse = escalate;
    writes comment_item(op::CommentItem, CommentItemRequest) -> CommentItemResponse = comment;
    writes link_items(op::LinkItems, LinkItemsRequest) -> LinkItemsResponse = link;
    reads list_queue(op::ListQueue, ListQueueRequest) -> ListQueueResponse = list;
    reads get_item(op::GetItem, GetItemRequest) -> GetItemResponse = get;
    acts decide_item(op::DecideItem, DecideItemRequest) -> DecideItemResponse = decide;
    acts approve_decision(op::ApproveDecision, ApproveDecisionRequest) -> ApproveDecisionResponse = approve_proposal;
    writes return_item(op::ReturnItem, ReturnItemRequest) -> ReturnItemResponse = give_back;
    reads get_queue_stats(op::GetQueueStats, GetQueueStatsRequest) -> GetQueueStatsResponse = stats;
    reads list_adjustments(op::ListAdjustments, ListAdjustmentsRequest) -> ListAdjustmentsResponse = adjustment_list;
    reads get_adjustment(op::GetAdjustment, GetAdjustmentRequest) -> GetAdjustmentResponse = adjustment_get;
    acts prepare_adjustment(op::PrepareAdjustment, PrepareAdjustmentRequest) -> PrepareAdjustmentResponse = adjustment_prepare;
    writes withdraw_adjustment(op::WithdrawAdjustment, WithdrawAdjustmentRequest) -> WithdrawAdjustmentResponse = adjustment_withdraw;
    writes enter_amount(op::EnterAmount, EnterAmountRequest) -> EnterAmountResponse = adjustment_enter;
    acts approve_adjustment(op::ApproveAdjustment, ApproveAdjustmentRequest) -> ApproveAdjustmentResponse = adjustment_approve;
    writes reject_adjustment(op::RejectAdjustment, RejectAdjustmentRequest) -> RejectAdjustmentResponse = adjustment_reject;
    reads get_system_state(op::GetSystemState, GetSystemStateRequest) -> GetSystemStateResponse = system_state;
    writes sign_checklist(op::SignChecklist, SignChecklistRequest) -> SignChecklistResponse = checklist_sign;
    writes write_shift_note(op::WriteShiftNote, WriteShiftNoteRequest) -> WriteShiftNoteResponse = note_write;
    writes acknowledge_shift_note(op::AcknowledgeShiftNote, AcknowledgeShiftNoteRequest) -> AcknowledgeShiftNoteResponse = note_acknowledge;
    writes publish_announcement(op::PublishAnnouncement, PublishAnnouncementRequest) -> PublishAnnouncementResponse = announce;
    writes declare_staff_link(op::DeclareStaffLink, DeclareStaffLinkRequest) -> DeclareStaffLinkResponse = link_declare;
    reads get_day(op::GetDay, GetDayRequest) -> GetDayResponse = day_get;
    writes confirm_presence(op::ConfirmPresence, ConfirmPresenceRequest) -> ConfirmPresenceResponse = presence_confirm;
    reads list_exports(op::ListExports, ListExportsRequest) -> ListExportsResponse = export_list;
    reads get_export(op::GetExport, GetExportRequest) -> GetExportResponse = export_get;
    acts request_export(op::RequestExport, RequestExportRequest) -> RequestExportResponse = export_request;
    writes download_export(op::DownloadExport, DownloadExportRequest) -> DownloadExportResponse = export_download;
    reads list_bulk(op::ListBulk, ListBulkRequest) -> ListBulkResponse = bulk_list;
    reads get_bulk(op::GetBulk, GetBulkRequest) -> GetBulkResponse = bulk_get;
    acts prepare_bulk(op::PrepareBulk, PrepareBulkRequest) -> PrepareBulkResponse = bulk_prepare;
    acts approve_bulk(op::ApproveBulk, ApproveBulkRequest) -> ApproveBulkResponse = bulk_approve;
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
