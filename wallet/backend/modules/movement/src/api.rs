// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine as [`MovementApi`]. What a later step builds answers `FeatureDisabled` and
//! changes nothing.

use core::future::{Future, ready};

use kit_contract::{Admitted, DbStore, Halt, Refusal, Refused, Store};
use kit_db::{Context, DbError};
use kit_errors::{Failure, GeneralError, ToRead, UnknownCode, Unresolved};
use pricing_limits::PricingFault;

use crate::engine::{Engine, Fault};
use crate::{
    ApproveOnlineCardRequest, ApproveOnlineCardResponse, ApproveWithPinRequest,
    ApproveWithPinResponse, CancelRequest, CancelResponse, DecideApprovalRequest,
    DecideApprovalResponse, EndMandateRequest, EndMandateResponse, GetByReferenceRequest,
    GetByReferenceResponse, GetContainerRequest, GetContainerResponse, GetForCaseRequest,
    GetForCaseResponse, GetForMerchantRequest, GetForMerchantResponse, GetMandateRequest,
    GetMandateResponse, GetRequest, GetResponse, GetStateRequest, GetStateResponse, ListRequest,
    ListResponse, MovementApi, MovementError, PutMandateRequest, PutMandateResponse, QuoteRequest,
    QuoteResponse, ReceivePaymentRequest, ReceivePaymentResponse, ReplayRequest, ReplayResponse,
    ReportResultRequest, ReportResultResponse, ResolveRequest, ResolveResponse, ReverseRequest,
    ReverseResponse, SubmitContainerRequest, SubmitContainerResponse, SubmitRequest,
    SubmitResponse, op,
};

const LATER: GeneralError = GeneralError::FeatureDisabled;

/// A failure of the database after which nothing was changed.
fn failed(error: DbError) -> Refused {
    match error.general() {
        Some(general) => general.into(),
        None => Failure::internal(error).into(),
    }
}

/// How the engine's refusal or failure reaches the caller.
pub(crate) fn refusal(fault: Fault) -> Refusal<MovementError> {
    use wallets::Fault as Wallet;
    let passed = match fault {
        Fault::Refused(error) => return Refusal::Module(error),
        Fault::General(error)
        | Fault::Wallet(Wallet::General(error) | Wallet::Ledger(ledger::Fault::General(error))) => {
            error.into()
        }
        Fault::Wallet(Wallet::Refused(error)) => Refused::of(error),
        Fault::Wallet(Wallet::Ledger(ledger::Fault::Refused(error))) => Refused::of(error),
        Fault::CutOff(error) => Failure::from(error).into(),
        Fault::Pricing(PricingFault::Refused(error)) => Refused::from(Failure::from(error)),
        Fault::Database(error) => failed(error),
        Fault::Pin(refused) | Fault::Booking(refused) => *refused,
        other => Failure::internal(other).into(),
    };
    Refusal::Passed(passed)
}

fn halt(fault: Fault) -> Halt<MovementError> {
    match fault {
        Fault::Unsettled(movement, cause) => Halt::Unknown(
            Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, ToRead::from(movement))
                .with_cause(cause),
        ),
        other => match refusal(other) {
            Refusal::Module(error) => Halt::Module(error),
            Refusal::Passed(refused) => Halt::Passed(refused),
        },
    }
}

/// Operations that act and are built later.
macro_rules! later_acts {
    ($($method:ident($request:ty) -> $answer:ty = $op:ident;)+) => {$(
        fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, Halt<MovementError>>> + Send {
            ready(Err(Halt::Passed(LATER.into())))
        }
    )+};
}

/// Operations that write in the caller's transaction and are built later.
macro_rules! later_writes {
    ($($method:ident($request:ty) -> $answer:ty = $op:ident;)+) => {$(
        fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, Refusal<MovementError>>> + Send {
            ready(Err(Refusal::Passed(LATER.into())))
        }
    )+};
}

impl MovementApi for Engine {
    type Store = DbStore;

    async fn quote(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Quote>,
        request: QuoteRequest,
    ) -> Result<QuoteResponse, Halt<MovementError>> {
        Engine::quote(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn submit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Submit>,
        request: SubmitRequest,
    ) -> Result<SubmitResponse, Halt<MovementError>> {
        Engine::submit(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn receive_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReceivePayment>,
        request: ReceivePaymentRequest,
    ) -> Result<ReceivePaymentResponse, Halt<MovementError>> {
        Engine::receive_payment(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn get(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Get>,
        request: GetRequest,
    ) -> Result<GetResponse, Refusal<MovementError>> {
        let found = self.details_of(ctx, admitted, request.movement_id).await;
        Ok(GetResponse {
            details: found.map_err(refusal)?,
        })
    }

    async fn get_by_reference(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetByReference>,
        request: GetByReferenceRequest,
    ) -> Result<GetByReferenceResponse, Refusal<MovementError>> {
        let reference = request.reference.to_string();
        let found = self.details_by_reference(ctx, admitted, &reference).await;
        Ok(GetByReferenceResponse {
            details: found.map_err(refusal)?,
        })
    }

    async fn list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::List>,
        request: ListRequest,
    ) -> Result<ListResponse, Refusal<MovementError>> {
        self.list_of(ctx, admitted, &request).await.map_err(refusal)
    }

    async fn approve_with_pin(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveWithPin>,
        request: ApproveWithPinRequest,
    ) -> Result<ApproveWithPinResponse, Halt<MovementError>> {
        Engine::approve_with_pin(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn decide_approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApproval>,
        request: DecideApprovalRequest,
    ) -> Result<DecideApprovalResponse, Halt<MovementError>> {
        Engine::decide_approval(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn put_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutMandate>,
        request: PutMandateRequest,
    ) -> Result<PutMandateResponse, Halt<MovementError>> {
        Engine::put_mandate(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn end_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndMandate>,
        request: EndMandateRequest,
    ) -> Result<EndMandateResponse, Halt<MovementError>> {
        Engine::end_mandate(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn reverse(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Reverse>,
        request: ReverseRequest,
    ) -> Result<ReverseResponse, Halt<MovementError>> {
        Engine::reverse(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn cancel(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Cancel>,
        request: CancelRequest,
    ) -> Result<CancelResponse, Halt<MovementError>> {
        Engine::cancel(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    later_acts! {
        approve_online_card(ApproveOnlineCardRequest) -> ApproveOnlineCardResponse = ApproveOnlineCard;
    }

    async fn get_state(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetState>,
        request: GetStateRequest,
    ) -> Result<GetStateResponse, Refusal<MovementError>> {
        Engine::get_state(self, ctx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn get_for_merchant(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetForMerchant>,
        request: GetForMerchantRequest,
    ) -> Result<GetForMerchantResponse, Refusal<MovementError>> {
        Engine::get_for_merchant(self, ctx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn get_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetMandate>,
        request: GetMandateRequest,
    ) -> Result<GetMandateResponse, Refusal<MovementError>> {
        Engine::get_mandate(self, ctx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn get_for_case(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetForCase>,
        request: GetForCaseRequest,
    ) -> Result<GetForCaseResponse, Refusal<MovementError>> {
        Engine::get_for_case(self, ctx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn submit_container(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitContainer>,
        request: SubmitContainerRequest,
    ) -> Result<SubmitContainerResponse, Halt<MovementError>> {
        Engine::submit_container(self, ctx, admitted, request)
            .await
            .map_err(halt)
    }

    async fn get_container(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetContainer>,
        request: GetContainerRequest,
    ) -> Result<GetContainerResponse, Refusal<MovementError>> {
        Engine::get_container(self, ctx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn resolve(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Resolve>,
        request: ResolveRequest,
    ) -> Result<ResolveResponse, Refusal<MovementError>> {
        Engine::resolve(self, tx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn report_result(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReportResult>,
        request: ReportResultRequest,
    ) -> Result<ReportResultResponse, Refusal<MovementError>> {
        Engine::report_result(self, tx, admitted, request)
            .await
            .map_err(refusal)
    }

    later_writes! {
        replay(ReplayRequest) -> ReplayResponse = Replay;
    }
}
