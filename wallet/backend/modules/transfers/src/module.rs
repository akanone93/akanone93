// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One that is not built yet answers `FeatureDisabled`: its
//! line leaves the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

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
        let day = 86_400;
        rules.check_max_age = rules.check_max_age.clamp(
            core::time::Duration::from_secs(day),
            core::time::Duration::from_secs(730 * day),
        );
        rules.check_timeout = rules.check_timeout.clamp(
            core::time::Duration::from_secs(1),
            core::time::Duration::from_secs(15),
        );
        rules.lookups_per_hour = rules.lookups_per_hour.clamp(3, 100);
        rules.lookups_per_day = rules.lookups_per_day.clamp(10, 500);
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

    unbuilt!(reads list_corridors(ListCorridors, ListCorridorsRequest) -> ListCorridorsResponse);
    unbuilt!(reads get_remittance(GetRemittance, GetRemittanceRequest) -> GetRemittanceResponse);
    unbuilt!(acts cancel_remittance(CancelRemittance, CancelRemittanceRequest) -> CancelRemittanceResponse);
    unbuilt!(acts create_schedule(CreateSchedule, CreateScheduleRequest) -> CreateScheduleResponse);
    unbuilt!(acts change_schedule(ChangeSchedule, ChangeScheduleRequest) -> ChangeScheduleResponse);
    unbuilt!(reads list_schedules(ListSchedules, ListSchedulesRequest) -> ListSchedulesResponse);
    unbuilt!(writes pause_schedule(PauseSchedule, PauseScheduleRequest) -> PauseScheduleResponse);
    unbuilt!(writes resume_schedule(ResumeSchedule, ResumeScheduleRequest) -> ResumeScheduleResponse);
    unbuilt!(acts cancel_schedule(CancelSchedule, CancelScheduleRequest) -> CancelScheduleResponse);
    unbuilt!(writes create_request(CreateRequest, CreateRequestRequest) -> CreateRequestResponse);
    unbuilt!(reads list_requests(ListRequests, ListRequestsRequest) -> ListRequestsResponse);
    unbuilt!(acts answer_request(AnswerRequest, AnswerRequestRequest) -> AnswerRequestResponse);
    unbuilt!(writes remind_request(RemindRequest, RemindRequestRequest) -> RemindRequestResponse);
    unbuilt!(writes cancel_request(CancelRequest, CancelRequestRequest) -> CancelRequestResponse);
    unbuilt!(writes create_split(CreateSplit, CreateSplitRequest) -> CreateSplitResponse);
    unbuilt!(writes close_split(CloseSplit, CloseSplitRequest) -> CloseSplitResponse);
    unbuilt!(writes block_sender(BlockSender, BlockSenderRequest) -> BlockSenderResponse);
    unbuilt!(writes unblock_sender(UnblockSender, UnblockSenderRequest) -> UnblockSenderResponse);
    unbuilt!(writes set_findable(SetFindable, SetFindableRequest) -> SetFindableResponse);
    unbuilt!(acts request_recall(RequestRecall, RequestRecallRequest) -> RequestRecallResponse);
    unbuilt!(acts answer_recall(AnswerRecall, AnswerRecallRequest) -> AnswerRecallResponse);
    unbuilt!(writes escalate_recall(EscalateRecall, EscalateRecallRequest) -> EscalateRecallResponse);
    unbuilt!(reads list_recalls(ListRecalls, ListRecallsRequest) -> ListRecallsResponse);
}
