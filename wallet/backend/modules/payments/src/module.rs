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
    AllowDebitsRequest, AllowDebitsResponse, AnswerDebitMandateRequest, AnswerDebitMandateResponse,
    BlockDebitsRequest, BlockDebitsResponse, CancelAutoPayRequest, CancelAutoPayResponse,
    GetBillRequest, GetBillResponse, GetBillerStatisticsRequest, GetBillerStatisticsResponse,
    GetTokenRequest, GetTokenResponse, ListBillersRequest, ListBillersResponse, ListDebitsRequest,
    ListDebitsResponse, ListProductsRequest, ListProductsResponse, ListPurchasesRequest,
    ListPurchasesResponse, ListSavedBillersRequest, ListSavedBillersResponse, PauseAutoPayRequest,
    PauseAutoPayResponse, PaymentApi, PaymentError, PrepareAirtimeRequest, PrepareAirtimeResponse,
    PrepareBillRequest, PrepareBillResponse, PrepareMerchantRequest, PrepareMerchantResponse,
    ReclaimDebitRequest, ReclaimDebitResponse, RemoveBillerRequest, RemoveBillerResponse,
    RemoveFavouriteRequest, RemoveFavouriteResponse, ReportBillMismatchRequest,
    ReportBillMismatchResponse, ResumeAutoPayRequest, ResumeAutoPayResponse, SaveBillerRequest,
    SaveBillerResponse, SaveFavouriteRequest, SaveFavouriteResponse, SendTokenRequest,
    SendTokenResponse, SetAutoPayRequest, SetAutoPayResponse, SetBillerStateRequest,
    SetBillerStateResponse, SkipAutoPayRequest, SkipAutoPayResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct PaymentModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<PaymentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<PaymentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<PaymentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl PaymentApi for PaymentModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads list_billers(op::ListBillers, ListBillersRequest) -> ListBillersResponse;
    reads list_products(op::ListProducts, ListProductsRequest) -> ListProductsResponse;
    acts get_bill(op::GetBill, GetBillRequest) -> GetBillResponse;
    writes report_bill_mismatch(op::ReportBillMismatch, ReportBillMismatchRequest) -> ReportBillMismatchResponse;
    acts prepare_bill(op::PrepareBill, PrepareBillRequest) -> PrepareBillResponse;
    acts prepare_airtime(op::PrepareAirtime, PrepareAirtimeRequest) -> PrepareAirtimeResponse;
    acts prepare_merchant(op::PrepareMerchant, PrepareMerchantRequest) -> PrepareMerchantResponse;
    reads get_token(op::GetToken, GetTokenRequest) -> GetTokenResponse;
    acts send_token(op::SendToken, SendTokenRequest) -> SendTokenResponse;
    reads list_purchases(op::ListPurchases, ListPurchasesRequest) -> ListPurchasesResponse;
    acts save_biller(op::SaveBiller, SaveBillerRequest) -> SaveBillerResponse;
    reads list_saved_billers(op::ListSavedBillers, ListSavedBillersRequest) -> ListSavedBillersResponse;
    writes remove_biller(op::RemoveBiller, RemoveBillerRequest) -> RemoveBillerResponse;
    acts save_favourite(op::SaveFavourite, SaveFavouriteRequest) -> SaveFavouriteResponse;
    writes remove_favourite(op::RemoveFavourite, RemoveFavouriteRequest) -> RemoveFavouriteResponse;
    acts set_auto_pay(op::SetAutoPay, SetAutoPayRequest) -> SetAutoPayResponse;
    writes skip_auto_pay(op::SkipAutoPay, SkipAutoPayRequest) -> SkipAutoPayResponse;
    writes pause_auto_pay(op::PauseAutoPay, PauseAutoPayRequest) -> PauseAutoPayResponse;
    writes resume_auto_pay(op::ResumeAutoPay, ResumeAutoPayRequest) -> ResumeAutoPayResponse;
    acts cancel_auto_pay(op::CancelAutoPay, CancelAutoPayRequest) -> CancelAutoPayResponse;
    reads list_debits(op::ListDebits, ListDebitsRequest) -> ListDebitsResponse;
    acts answer_debit_mandate(op::AnswerDebitMandate, AnswerDebitMandateRequest) -> AnswerDebitMandateResponse;
    writes block_debits(op::BlockDebits, BlockDebitsRequest) -> BlockDebitsResponse;
    writes allow_debits(op::AllowDebits, AllowDebitsRequest) -> AllowDebitsResponse;
    acts reclaim_debit(op::ReclaimDebit, ReclaimDebitRequest) -> ReclaimDebitResponse;
    writes set_biller_state(op::SetBillerState, SetBillerStateRequest) -> SetBillerStateResponse;
    reads get_biller_statistics(op::GetBillerStatistics, GetBillerStatisticsRequest) -> GetBillerStatisticsResponse;
}
