// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One that is not built yet answers `FeatureDisabled`: its
//! line leaves the list when its function is written.

use std::sync::Arc;

use kit_contract::{Admitted, Caller, DbStore, Declared, Halt, Refusal, Store};
use kit_db::{Cause, Context};
use kit_ids::{Clock, Random};

use crate::fault::{Fault, not_found};
use crate::once::{Keys, Once};
use crate::ports::{Outside, Rules};
use crate::{
    AddPayeeRequest, AddPayeeResponse, AnswerRecallRequest, AnswerRecallResponse,
    AnswerRequestRequest, AnswerRequestResponse, BlockSenderRequest, BlockSenderResponse,
    CancelRemittanceRequest, CancelRemittanceResponse, CancelRequestRequest, CancelRequestResponse,
    CancelScheduleRequest, CancelScheduleResponse, ChangeScheduleRequest, ChangeScheduleResponse,
    CheckPayeeRequest, CheckPayeeResponse, CloseSplitRequest, CloseSplitResponse,
    CreateRequestRequest, CreateRequestResponse, CreateScheduleRequest, CreateScheduleResponse,
    CreateSplitRequest, CreateSplitResponse, EscalateRecallRequest, EscalateRecallResponse,
    GetRemittanceRequest, GetRemittanceResponse, ListCorridorsRequest, ListCorridorsResponse,
    ListEvidenceRequest, ListEvidenceResponse, ListPayeesRequest, ListPayeesResponse,
    ListRecallsRequest, ListRecallsResponse, ListRequestsRequest, ListRequestsResponse,
    ListSchedulesRequest, ListSchedulesResponse, PauseScheduleRequest, PauseScheduleResponse,
    PrepareRequest, PrepareResponse, RemindRequestRequest, RemindRequestResponse,
    RemovePayeeRequest, RemovePayeeResponse, RequestRecallRequest, RequestRecallResponse,
    ResolveReceiverRequest, ResolveReceiverResponse, ResumeScheduleRequest, ResumeScheduleResponse,
    SetFindableRequest, SetFindableResponse, SetInstantPaymentsRequest, SetInstantPaymentsResponse,
    TransferApi, TransferError, UnblockSenderRequest, UnblockSenderResponse, op,
};

/// The module over its database and the parts around it.
pub struct TransferModule<O> {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) keys: Keys,
    pub(crate) outside: Arc<O>,
}

/// The party of a customer who acts for himself. Who may act for a company, a child or
/// another part, and with which right, is not stated yet: such a caller is refused.
pub(crate) fn customer<O: Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    let principal = admitted.principal();
    if principal.caller() != Caller::Customer || principal.acting_for().is_some() {
        return Err(not_found());
    }
    let session = admitted.evidence().session();
    let session = session.ok_or(Fault::General(kit_errors::GeneralError::NotAuthenticated))?;
    Ok(session.party().to_string())
}

const DAY: u64 = 86_400;

fn bound_checks(rules: &mut Rules) {
    let secs = core::time::Duration::from_secs;
    rules.check_max_age = rules.check_max_age.clamp(secs(DAY), secs(730 * DAY));
    rules.check_timeout = rules.check_timeout.clamp(secs(1), secs(15));
    rules.lookups_per_hour = rules.lookups_per_hour.clamp(3, 100);
    rules.lookups_per_day = rules.lookups_per_day.clamp(10, 500);
}

fn bound_schedules(rules: &mut Rules) {
    let secs = core::time::Duration::from_secs;
    rules.run_minute = rules.run_minute.min(1439);
    rules.retry_minutes = rules.retry_minutes.map(|m| m.map(|m| m.min(1439)));
    rules.pause_after = rules.pause_after.clamp(1, 10);
    rules.preview_count = rules.preview_count.clamp(1, 24);
    rules.run_lease = rules.run_lease.clamp(secs(30), secs(3600));
}

fn bound_requests(rules: &mut Rules) {
    let secs = core::time::Duration::from_secs;
    rules.request_lifetime = rules.request_lifetime.clamp(secs(DAY), secs(30 * DAY));
    rules.requests_per_day = rules.requests_per_day.clamp(1, 200);
    rules.requests_per_receiver = rules.requests_per_receiver.clamp(1, 20);
    rules.claim_lifetime = rules.claim_lifetime.clamp(secs(DAY), secs(30 * DAY));
    rules.recall_window = rules.recall_window.clamp(secs(DAY), secs(400 * DAY));
    rules.recall_answer_time = rules.recall_answer_time.clamp(secs(DAY), secs(30 * DAY));
}

impl<O: Outside> TransferModule<O> {
    /// The module; `secret` is the key of its keyed hashes.
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        outside: Arc<O>,
        secret: &[u8],
    ) -> Self {
        Self {
            clock,
            random,
            keys: Keys::new(secret),
            outside,
        }
    }

    /// The settings, held inside the bounds of the document.
    pub(crate) fn rules(&self) -> Rules {
        let mut rules = self.outside.rules();
        bound_checks(&mut rules);
        bound_schedules(&mut rules);
        bound_requests(&mut rules);
        rules
    }

    /// Takes the key in a transaction of its own, for an operation with several steps.
    pub(crate) async fn begin(
        &self,
        ctx: &mut Context,
        once: &Once,
        name: &'static str,
    ) -> Result<Option<String>, Fault> {
        ctx.transaction_boxed(Cause::operation(name), |tx| {
            Box::pin(async move { once.take(tx).await })
        })
        .await
    }

    /// Keeps the answer of an operation with several steps.
    pub(crate) async fn end(
        &self,
        ctx: &mut Context,
        once: &Once,
        name: &'static str,
        answer: String,
    ) -> Result<String, Fault> {
        let answer = &answer;
        ctx.transaction_boxed(Cause::operation(name), |tx| {
            Box::pin(async move { once.keep(tx, answer).await })
        })
        .await
    }
}

macro_rules! unbuilt {
    (reads $method:ident($op:ident, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> Result<$answer, Refusal<TransferError>> {
            Err(crate::fault::unbuilt().into())
        }
    };
    (writes $method:ident($op:ident, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> Result<$answer, Refusal<TransferError>> {
            Err(crate::fault::unbuilt().into())
        }
    };
    (acts $method:ident($op:ident, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> Result<$answer, Halt<TransferError>> {
            Err(crate::fault::unbuilt().into())
        }
    };
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]
impl<O: Outside> TransferApi for TransferModule<O> {
    type Store = DbStore;

    async fn resolve_receiver(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResolveReceiver>,
        request: ResolveReceiverRequest,
    ) -> Result<ResolveReceiverResponse, Halt<TransferError>> {
        Ok(Box::pin(self.resolve(ctx, admitted, request)).await?)
    }

    async fn list_payees(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPayees>,
        request: ListPayeesRequest,
    ) -> Result<ListPayeesResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.list(ctx, admitted, request)).await?)
    }

    async fn add_payee(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddPayee>,
        request: AddPayeeRequest,
    ) -> Result<AddPayeeResponse, Halt<TransferError>> {
        Ok(Box::pin(self.add(ctx, admitted, request)).await?)
    }

    async fn remove_payee(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RemovePayee>,
        request: RemovePayeeRequest,
    ) -> Result<RemovePayeeResponse, Refusal<TransferError>> {
        Ok(self.remove(tx, admitted, request).await?)
    }

    async fn check_payee(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckPayee>,
        request: CheckPayeeRequest,
    ) -> Result<CheckPayeeResponse, Halt<TransferError>> {
        Ok(Box::pin(self.check(ctx, admitted, request)).await?)
    }

    async fn prepare(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Prepare>,
        request: PrepareRequest,
    ) -> Result<PrepareResponse, Halt<TransferError>> {
        Ok(Box::pin(self.quote(ctx, admitted, request)).await?)
    }

    async fn set_instant_payments(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetInstantPayments>,
        request: SetInstantPaymentsRequest,
    ) -> Result<SetInstantPaymentsResponse, Refusal<TransferError>> {
        Ok(self.set_instant(tx, admitted, request).await?)
    }

    async fn list_evidence(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListEvidence>,
        request: ListEvidenceRequest,
    ) -> Result<ListEvidenceResponse, Refusal<TransferError>> {
        Ok(self.evidence(ctx, admitted, request).await?)
    }

    async fn create_schedule(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateSchedule>,
        request: CreateScheduleRequest,
    ) -> Result<CreateScheduleResponse, Halt<TransferError>> {
        Ok(Box::pin(self.create_schedule_of(ctx, admitted, request)).await?)
    }

    async fn change_schedule(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangeSchedule>,
        request: ChangeScheduleRequest,
    ) -> Result<ChangeScheduleResponse, Halt<TransferError>> {
        Ok(Box::pin(self.change_schedule_of(ctx, admitted, request)).await?)
    }

    async fn list_schedules(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSchedules>,
        request: ListSchedulesRequest,
    ) -> Result<ListSchedulesResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.list_schedules_of(ctx, admitted, request)).await?)
    }

    async fn pause_schedule(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PauseSchedule>,
        request: PauseScheduleRequest,
    ) -> Result<PauseScheduleResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.pause_schedule_of(tx, admitted, request)).await?)
    }

    async fn resume_schedule(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ResumeSchedule>,
        request: ResumeScheduleRequest,
    ) -> Result<ResumeScheduleResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.resume_schedule_of(tx, admitted, request)).await?)
    }

    async fn cancel_schedule(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelSchedule>,
        request: CancelScheduleRequest,
    ) -> Result<CancelScheduleResponse, Halt<TransferError>> {
        Ok(Box::pin(self.cancel_schedule_of(ctx, admitted, request)).await?)
    }

    async fn create_request(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CreateRequest>,
        request: CreateRequestRequest,
    ) -> Result<CreateRequestResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.create_request_of(tx, admitted, request)).await?)
    }

    async fn list_requests(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRequests>,
        request: ListRequestsRequest,
    ) -> Result<ListRequestsResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.list_requests_of(ctx, admitted, request)).await?)
    }

    async fn answer_request(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerRequest>,
        request: AnswerRequestRequest,
    ) -> Result<AnswerRequestResponse, Halt<TransferError>> {
        Ok(Box::pin(self.answer_request_of(ctx, admitted, request)).await?)
    }

    async fn remind_request(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RemindRequest>,
        request: RemindRequestRequest,
    ) -> Result<RemindRequestResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.remind_request_of(tx, admitted, request)).await?)
    }

    async fn cancel_request(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CancelRequest>,
        request: CancelRequestRequest,
    ) -> Result<CancelRequestResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.cancel_request_of(tx, admitted, request)).await?)
    }

    async fn create_split(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CreateSplit>,
        request: CreateSplitRequest,
    ) -> Result<CreateSplitResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.create_split_of(tx, admitted, request)).await?)
    }

    async fn close_split(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CloseSplit>,
        request: CloseSplitRequest,
    ) -> Result<CloseSplitResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.close_split_of(tx, admitted, request)).await?)
    }

    async fn block_sender(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::BlockSender>,
        request: BlockSenderRequest,
    ) -> Result<BlockSenderResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.block_sender_of(tx, admitted, request)).await?)
    }

    async fn unblock_sender(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::UnblockSender>,
        request: UnblockSenderRequest,
    ) -> Result<UnblockSenderResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.unblock_sender_of(tx, admitted, request)).await?)
    }

    async fn set_findable(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetFindable>,
        request: SetFindableRequest,
    ) -> Result<SetFindableResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.set_findable_of(tx, admitted, request)).await?)
    }

    async fn request_recall(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestRecall>,
        request: RequestRecallRequest,
    ) -> Result<RequestRecallResponse, Halt<TransferError>> {
        Ok(Box::pin(self.request_recall_of(ctx, admitted, request)).await?)
    }

    async fn answer_recall(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerRecall>,
        request: AnswerRecallRequest,
    ) -> Result<AnswerRecallResponse, Halt<TransferError>> {
        Ok(Box::pin(self.answer_recall_of(ctx, admitted, request)).await?)
    }

    async fn escalate_recall(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EscalateRecall>,
        request: EscalateRecallRequest,
    ) -> Result<EscalateRecallResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.escalate_recall_of(tx, admitted, request)).await?)
    }

    async fn list_recalls(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRecalls>,
        request: ListRecallsRequest,
    ) -> Result<ListRecallsResponse, Refusal<TransferError>> {
        Ok(Box::pin(self.list_recalls_of(ctx, admitted, request)).await?)
    }

    unbuilt!(reads list_corridors(ListCorridors, ListCorridorsRequest) -> ListCorridorsResponse);
    unbuilt!(reads get_remittance(GetRemittance, GetRemittanceRequest) -> GetRemittanceResponse);
    unbuilt!(acts cancel_remittance(CancelRemittance, CancelRemittanceRequest) -> CancelRemittanceResponse);
}
