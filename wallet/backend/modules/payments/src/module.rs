// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One that is not built yet answers `FeatureDisabled`: its
//! line leaves the list when its function is written.

use std::sync::Arc;

use kit_contract::{Admitted, Caller, DbStore, Declared, Halt, Refusal, Store};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Clock, Random};

use crate::fault::{Fault, not_found};
use crate::once::{Keys, Once};
use crate::ports::{Outside, Rules};
use crate::{
    AllowDebitsRequest, AllowDebitsResponse, AllowProgramRequest, AllowProgramResponse,
    AnswerDebitMandateRequest, AnswerDebitMandateResponse, AnswerProgramPaymentRequest,
    AnswerProgramPaymentResponse, BlockDebitsRequest, BlockDebitsResponse, CancelAutoPayRequest,
    CancelAutoPayResponse, EndProgramRequest, EndProgramResponse, GetBillRequest, GetBillResponse,
    GetBillerStatisticsRequest, GetBillerStatisticsResponse, GetTokenRequest, GetTokenResponse,
    ListBillersRequest, ListBillersResponse, ListDebitsRequest, ListDebitsResponse,
    ListProductsRequest, ListProductsResponse, ListProgramPaymentsRequest,
    ListProgramPaymentsResponse, ListProgramsRequest, ListProgramsResponse, ListPurchasesRequest,
    ListPurchasesResponse, ListSavedBillersRequest, ListSavedBillersResponse, PauseAutoPayRequest,
    PauseAutoPayResponse, PayByProgramRequest, PayByProgramResponse, PaymentApi, PaymentError,
    PrepareAirtimeRequest, PrepareAirtimeResponse, PrepareBillRequest, PrepareBillResponse,
    PrepareMerchantRequest, PrepareMerchantResponse, ReclaimDebitRequest, ReclaimDebitResponse,
    RemoveBillerRequest, RemoveBillerResponse, RemoveFavouriteRequest, RemoveFavouriteResponse,
    ReportBillMismatchRequest, ReportBillMismatchResponse, ResumeAutoPayRequest,
    ResumeAutoPayResponse, SaveBillerRequest, SaveBillerResponse, SaveFavouriteRequest,
    SaveFavouriteResponse, SendTokenRequest, SendTokenResponse, SetAutoPayRequest,
    SetAutoPayResponse, SetBillerStateRequest, SetBillerStateResponse, SkipAutoPayRequest,
    SkipAutoPayResponse, op,
};

/// The module over its database and the parts around it.
pub struct PaymentModule<O> {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) keys: Keys,
    pub(crate) seal: crate::seal::Seal,
    pub(crate) outside: Arc<O>,
    pub(crate) boundaries: kit_flow::Boundaries,
}

/// The purpose for which the module reads a personal value of a request.
pub(crate) struct Reading;

impl kit_class::Purpose for Reading {
    fn name(&self) -> &'static str {
        "payments"
    }
}

/// The party of a customer who acts for himself. Who may act for a company, a child or
/// another part is not stated yet: such a caller is refused.
pub(crate) fn customer<O: Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    let principal = admitted.principal();
    if principal.caller() != Caller::Customer || principal.acting_for().is_some() {
        return Err(not_found());
    }
    let session = admitted.evidence().session();
    let session = session.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
    Ok(session.party().to_string())
}

impl<O: Outside> PaymentModule<O> {
    /// The module; `secret` is the key of its keyed hashes and `seal` the key under which
    /// tokens are stored.
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        outside: Arc<O>,
        secret: &[u8],
        seal: &[u8; 32],
    ) -> Self {
        Self {
            seal: crate::seal::Seal::new(seal),
            clock,
            random,
            keys: Keys::new(secret),
            outside,
            boundaries: kit_flow::Boundaries::default(),
        }
    }

    /// Tells this register of each step boundary from now on.
    #[must_use]
    pub fn watched_by(mut self, boundaries: kit_flow::Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// The settings, held inside the bounds of the document.
    pub(crate) fn rules(&self) -> Rules {
        self.outside.rules().bounded()
    }

    /// Takes the key in a transaction of its own, for an operation with several steps.
    pub(crate) async fn begin(
        &self,
        ctx: &mut Context,
        once: &Once,
        name: &'static str,
    ) -> Result<Option<String>, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(name, "begin", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(name), |tx| {
            Box::pin(async move { once.take(tx).await })
        })
        .await
    }
}

impl<O: Outside> PaymentApi for PaymentModule<O> {
    type Store = DbStore;

    async fn list_billers(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListBillers>,
        request: ListBillersRequest,
    ) -> Result<ListBillersResponse, Refusal<PaymentError>> {
        Ok(self.billers(ctx, admitted, request).await?)
    }

    async fn list_products(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListProducts>,
        request: ListProductsRequest,
    ) -> Result<ListProductsResponse, Refusal<PaymentError>> {
        Ok(self.products(ctx, request).await?)
    }

    async fn get_bill(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetBill>,
        request: GetBillRequest,
    ) -> Result<GetBillResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.check_bill(ctx, admitted, request)).await?)
    }

    async fn report_bill_mismatch(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReportBillMismatch>,
        request: ReportBillMismatchRequest,
    ) -> Result<ReportBillMismatchResponse, Refusal<PaymentError>> {
        Ok(self.report_mismatch(tx, admitted, request).await?)
    }

    async fn prepare_bill(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareBill>,
        request: PrepareBillRequest,
    ) -> Result<PrepareBillResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.prepare_the_bill(ctx, admitted, request)).await?)
    }

    async fn list_purchases(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPurchases>,
        request: ListPurchasesRequest,
    ) -> Result<ListPurchasesResponse, Refusal<PaymentError>> {
        Ok(self.purchases(ctx, admitted, request).await?)
    }

    async fn get_biller_statistics(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetBillerStatistics>,
        request: GetBillerStatisticsRequest,
    ) -> Result<GetBillerStatisticsResponse, Refusal<PaymentError>> {
        Ok(self.statistics(ctx, request).await?)
    }

    async fn get_token(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetToken>,
        request: GetTokenRequest,
    ) -> Result<GetTokenResponse, Refusal<PaymentError>> {
        Ok(Box::pin(self.read_token(ctx, admitted, request)).await?)
    }

    async fn send_token(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SendToken>,
        request: SendTokenRequest,
    ) -> Result<SendTokenResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.resend_token(ctx, admitted, request)).await?)
    }

    async fn save_biller(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SaveBiller>,
        request: SaveBillerRequest,
    ) -> Result<SaveBillerResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.save(ctx, admitted, request)).await?)
    }

    async fn list_saved_billers(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSavedBillers>,
        _: ListSavedBillersRequest,
    ) -> Result<ListSavedBillersResponse, Refusal<PaymentError>> {
        Ok(self.list_saved(ctx, admitted).await?)
    }

    async fn remove_biller(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RemoveBiller>,
        request: RemoveBillerRequest,
    ) -> Result<RemoveBillerResponse, Refusal<PaymentError>> {
        Ok(self.forget_biller(tx, admitted, request).await?)
    }

    async fn save_favourite(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SaveFavourite>,
        request: SaveFavouriteRequest,
    ) -> Result<SaveFavouriteResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.keep_favourite(ctx, admitted, request)).await?)
    }

    async fn remove_favourite(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RemoveFavourite>,
        request: RemoveFavouriteRequest,
    ) -> Result<RemoveFavouriteResponse, Refusal<PaymentError>> {
        Ok(self.forget_favourite(tx, admitted, request).await?)
    }

    async fn prepare_airtime(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareAirtime>,
        request: PrepareAirtimeRequest,
    ) -> Result<PrepareAirtimeResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.prepare_the_top_up(ctx, admitted, request)).await?)
    }

    async fn set_biller_state(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetBillerState>,
        request: SetBillerStateRequest,
    ) -> Result<SetBillerStateResponse, Refusal<PaymentError>> {
        Ok(self.set_state(tx, admitted, request).await?)
    }

    async fn set_auto_pay(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetAutoPay>,
        request: SetAutoPayRequest,
    ) -> Result<SetAutoPayResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.set_up_auto(ctx, admitted, request)).await?)
    }

    async fn cancel_auto_pay(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelAutoPay>,
        request: CancelAutoPayRequest,
    ) -> Result<CancelAutoPayResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.cancel_auto(ctx, admitted, request)).await?)
    }

    async fn skip_auto_pay(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SkipAutoPay>,
        request: SkipAutoPayRequest,
    ) -> Result<SkipAutoPayResponse, Refusal<PaymentError>> {
        Ok(self.skip_run(tx, admitted, request).await?)
    }

    async fn pause_auto_pay(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PauseAutoPay>,
        request: PauseAutoPayRequest,
    ) -> Result<PauseAutoPayResponse, Refusal<PaymentError>> {
        Ok(self.pause(tx, admitted, request).await?)
    }

    async fn resume_auto_pay(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ResumeAutoPay>,
        request: ResumeAutoPayRequest,
    ) -> Result<ResumeAutoPayResponse, Refusal<PaymentError>> {
        Ok(self.resume(tx, admitted, request).await?)
    }

    async fn prepare_merchant(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareMerchant>,
        request: PrepareMerchantRequest,
    ) -> Result<PrepareMerchantResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.prepare_the_shop(ctx, admitted, request)).await?)
    }

    async fn list_debits(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDebits>,
        request: ListDebitsRequest,
    ) -> Result<ListDebitsResponse, Refusal<PaymentError>> {
        Ok(Box::pin(self.debits_of(ctx, admitted, request)).await?)
    }

    async fn answer_debit_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerDebitMandate>,
        request: AnswerDebitMandateRequest,
    ) -> Result<AnswerDebitMandateResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.answer_mandate(ctx, admitted, request)).await?)
    }

    async fn block_debits(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::BlockDebits>,
        request: BlockDebitsRequest,
    ) -> Result<BlockDebitsResponse, Refusal<PaymentError>> {
        Ok(Box::pin(self.block(tx, admitted, request)).await?)
    }

    async fn allow_debits(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AllowDebits>,
        request: AllowDebitsRequest,
    ) -> Result<AllowDebitsResponse, Refusal<PaymentError>> {
        Ok(Box::pin(self.allow(tx, admitted, request)).await?)
    }

    async fn allow_program(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AllowProgram>,
        request: AllowProgramRequest,
    ) -> Result<AllowProgramResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.allow_the_program(ctx, admitted, request)).await?)
    }

    async fn list_programs(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPrograms>,
        _: ListProgramsRequest,
    ) -> Result<ListProgramsResponse, Refusal<PaymentError>> {
        Ok(self.programs_of(ctx, admitted).await?)
    }

    async fn list_program_payments(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListProgramPayments>,
        request: ListProgramPaymentsRequest,
    ) -> Result<ListProgramPaymentsResponse, Refusal<PaymentError>> {
        Ok(self.program_payments(ctx, admitted, request).await?)
    }

    async fn answer_program_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerProgramPayment>,
        request: AnswerProgramPaymentRequest,
    ) -> Result<AnswerProgramPaymentResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.answer_the_program(ctx, admitted, request)).await?)
    }

    async fn end_program(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EndProgram>,
        request: EndProgramRequest,
    ) -> Result<EndProgramResponse, Refusal<PaymentError>> {
        Ok(self.end_the_program(tx, admitted, request).await?)
    }

    async fn pay_by_program(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PayByProgram>,
        request: PayByProgramRequest,
    ) -> Result<PayByProgramResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.pay_as_program(ctx, admitted, request)).await?)
    }

    async fn reclaim_debit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReclaimDebit>,
        request: ReclaimDebitRequest,
    ) -> Result<ReclaimDebitResponse, Halt<PaymentError>> {
        Ok(Box::pin(self.reclaim(ctx, admitted, request)).await?)
    }
}
