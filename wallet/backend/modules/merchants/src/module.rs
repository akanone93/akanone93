// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations.

use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Halt, Refusal};
use kit_db::Context;
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};

use crate::{
    AcceptContractRequest, AcceptContractResponse, AcceptDisputeRequest, AcceptDisputeResponse,
    AddCashierRequest, AddCashierResponse, AddShopRequest, AddShopResponse, AddTillRequest,
    AddTillResponse, ApplyRequest, ApplyResponse, ApproveContractRequest, ApproveContractResponse,
    ApproveNameRequest, ApproveNameResponse, CancelLinkRequest, CancelLinkResponse,
    CancelOnlinePaymentRequest, CancelOnlinePaymentResponse, ChangeCategoryRequest,
    ChangeCategoryResponse, ChangeNameRequest, ChangeNameResponse, CheckReceiptRequest,
    CheckReceiptResponse, CloseRequest, CloseResponse, CloseShiftRequest, CloseShiftResponse,
    CreateDynamicCodeRequest, CreateDynamicCodeResponse, CreateKeyRequest, CreateKeyResponse,
    CreateLinkRequest, CreateLinkResponse, CreateOnlinePaymentRequest, CreateOnlinePaymentResponse,
    DecideApplicationRequest, DecideApplicationResponse, EndPayoutAccountRequest,
    EndPayoutAccountResponse, GetMerchantRequest, GetMerchantResponse, GetOnlinePaymentRequest,
    GetOnlinePaymentResponse, GetOwnMerchantRequest, GetOwnMerchantResponse, GetPaperRequest,
    GetPaperResponse, GetPaymentRequest, GetPaymentResponse, GetPosterRequest, GetPosterResponse,
    GetPriceListRequest, GetPriceListResponse, GetReportRequest, GetReportResponse,
    GetSettlementRequest, GetSettlementResponse, ListDisputesRequest, ListDisputesResponse,
    ListKeysRequest, ListKeysResponse, ListLinksRequest, ListLinksResponse, ListMerchantsRequest,
    ListMerchantsResponse, ListPaymentsRequest, ListPaymentsResponse, ListWebhooksRequest,
    ListWebhooksResponse, MerchantApi, MerchantError, OpenCheckoutRequest, OpenCheckoutResponse,
    OpenShiftRequest, OpenShiftResponse, Outside, PrepareRefundRequest, PrepareRefundResponse,
    PutPriceListRequest, PutPriceListResponse, PutWebhookRequest, PutWebhookResponse,
    RefundOnlinePaymentRequest, RefundOnlinePaymentResponse, RemoveAccessRequest,
    RemoveAccessResponse, RepeatNoticesRequest, RepeatNoticesResponse, ReplaceCodeRequest,
    ReplaceCodeResponse, RequestByCustomerCodeRequest, RequestByCustomerCodeResponse,
    ResolveCodeRequest, ResolveCodeResponse, RevokeKeyRequest, RevokeKeyResponse, SetStatusRequest,
    SetStatusResponse, StartCardPaymentRequest, StartCardPaymentResponse, SubmitEvidenceRequest,
    SubmitEvidenceResponse, UpdateAccessRequest, UpdateAccessResponse, UpdateShopRequest,
    UpdateShopResponse, UpdateTillRequest, UpdateTillResponse, UpgradeRequest, UpgradeResponse, op,
};

/// The module over its database and what it needs from others.
pub struct MerchantModule<O> {
    pub(crate) outside: O,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) boundaries: Boundaries,
}

impl<O: Outside> MerchantModule<O> {
    /// The module with what it needs from others.
    pub fn new(outside: O, clock: Arc<dyn Clock>, random: Arc<dyn Random>) -> Self {
        Self {
            outside,
            clock,
            random,
            boundaries: Boundaries::default(),
        }
    }

    /// Watches the step boundaries. For tests that stop the program there.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }

    /// What the module reaches outside.
    pub const fn outside(&self) -> &O {
        &self.outside
    }
}

macro_rules! operation {
    (built_reads $method:ident($op:ty, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            context: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<MerchantError>> {
            let done = self.$work(context, admitted, request).await;
            done.map_err(|fault| Refusal::from(fault))
        }
    };
    (built_acts $method:ident($op:ty, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            context: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Halt<MerchantError>> {
            let done = self.$work(context, admitted, request).await;
            done.map_err(|fault| Halt::from(Refusal::from(fault)))
        }
    };
}

macro_rules! operations {
    ($($kind:ident $method:ident($op:ty, $request:ty) -> $answer:ty $(= $work:ident)?;)+) => {
        impl<O: Outside> MerchantApi for MerchantModule<O> {
            type Store = DbStore;

            $(operation!($kind $method($op, $request) -> $answer $(= $work)?);)+
        }
    };
}

operations! {
    built_acts apply(op::Apply, ApplyRequest) -> ApplyResponse = apply_for;
    built_acts upgrade(op::Upgrade, UpgradeRequest) -> UpgradeResponse = ask_upgrade;
    built_reads get_merchant(op::GetMerchant, GetMerchantRequest) -> GetMerchantResponse = merchant;
    built_reads get_own_merchant(op::GetOwnMerchant, GetOwnMerchantRequest) -> GetOwnMerchantResponse = own;
    built_reads list_merchants(op::ListMerchants, ListMerchantsRequest) -> ListMerchantsResponse = merchants;
    built_acts accept_contract(op::AcceptContract, AcceptContractRequest) -> AcceptContractResponse = take_contract;
    built_acts decide_application(op::DecideApplication, DecideApplicationRequest) -> DecideApplicationResponse = decide_on;
    built_acts approve_contract(op::ApproveContract, ApproveContractRequest) -> ApproveContractResponse = sign_contract;
    built_acts approve_name(op::ApproveName, ApproveNameRequest) -> ApproveNameResponse = decide_name;
    built_acts add_shop(op::AddShop, AddShopRequest) -> AddShopResponse = new_shop;
    built_acts add_till(op::AddTill, AddTillRequest) -> AddTillResponse = new_till;
    built_acts update_shop(op::UpdateShop, UpdateShopRequest) -> UpdateShopResponse = change_shop;
    built_acts update_till(op::UpdateTill, UpdateTillRequest) -> UpdateTillResponse = change_till;
    built_acts add_cashier(op::AddCashier, AddCashierRequest) -> AddCashierResponse = add_person;
    built_acts update_access(op::UpdateAccess, UpdateAccessRequest) -> UpdateAccessResponse = change_person;
    built_acts remove_access(op::RemoveAccess, RemoveAccessRequest) -> RemoveAccessResponse = end_person;
    built_acts change_name(op::ChangeName, ChangeNameRequest) -> ChangeNameResponse = propose_name;
    built_acts change_category(op::ChangeCategory, ChangeCategoryRequest) -> ChangeCategoryResponse = propose_category;
    built_acts open_shift(op::OpenShift, OpenShiftRequest) -> OpenShiftResponse = begin_shift;
    built_acts close_shift(op::CloseShift, CloseShiftRequest) -> CloseShiftResponse = end_shift;
    built_acts create_dynamic_code(op::CreateDynamicCode, CreateDynamicCodeRequest) -> CreateDynamicCodeResponse = new_code;
    built_acts create_link(op::CreateLink, CreateLinkRequest) -> CreateLinkResponse = new_link;
    built_acts cancel_link(op::CancelLink, CancelLinkRequest) -> CancelLinkResponse = end_link;
    built_acts replace_code(op::ReplaceCode, ReplaceCodeRequest) -> ReplaceCodeResponse = new_poster;
    built_reads list_links(op::ListLinks, ListLinksRequest) -> ListLinksResponse = links;
    built_reads get_poster(op::GetPoster, GetPosterRequest) -> GetPosterResponse = poster_part;
    built_acts request_by_customer_code(op::RequestByCustomerCode, RequestByCustomerCodeRequest) -> RequestByCustomerCodeResponse = charge_by_code;
    built_reads resolve_code(op::ResolveCode, ResolveCodeRequest) -> ResolveCodeResponse = resolve;
    built_acts start_card_payment(op::StartCardPayment, StartCardPaymentRequest) -> StartCardPaymentResponse = begin_card;
    built_reads list_payments(op::ListPayments, ListPaymentsRequest) -> ListPaymentsResponse = payments;
    built_reads get_payment(op::GetPayment, GetPaymentRequest) -> GetPaymentResponse = payment;
    built_reads check_receipt(op::CheckReceipt, CheckReceiptRequest) -> CheckReceiptResponse = receipt_check;
    built_reads get_paper(op::GetPaper, GetPaperRequest) -> GetPaperResponse = own_paper;
    built_acts prepare_refund(op::PrepareRefund, PrepareRefundRequest) -> PrepareRefundResponse = ask_refund;
    built_reads get_settlement(op::GetSettlement, GetSettlementRequest) -> GetSettlementResponse = settlement;
    built_reads get_price_list(op::GetPriceList, GetPriceListRequest) -> GetPriceListResponse = prices;
    built_acts put_price_list(op::PutPriceList, PutPriceListRequest) -> PutPriceListResponse = set_prices;
    built_reads get_report(op::GetReport, GetReportRequest) -> GetReportResponse = report;
    built_reads list_disputes(op::ListDisputes, ListDisputesRequest) -> ListDisputesResponse = disputes;
    built_acts submit_evidence(op::SubmitEvidence, SubmitEvidenceRequest) -> SubmitEvidenceResponse = hand_in;
    built_acts accept_dispute(op::AcceptDispute, AcceptDisputeRequest) -> AcceptDisputeResponse = give_in;
    built_acts create_key(op::CreateKey, CreateKeyRequest) -> CreateKeyResponse = new_key;
    built_acts put_webhook(op::PutWebhook, PutWebhookRequest) -> PutWebhookResponse = set_webhook;
    built_acts revoke_key(op::RevokeKey, RevokeKeyRequest) -> RevokeKeyResponse = end_key;
    built_acts repeat_notices(op::RepeatNotices, RepeatNoticesRequest) -> RepeatNoticesResponse = send_again;
    built_reads list_keys(op::ListKeys, ListKeysRequest) -> ListKeysResponse = keys;
    built_reads list_webhooks(op::ListWebhooks, ListWebhooksRequest) -> ListWebhooksResponse = webhooks;
    built_reads open_checkout(op::OpenCheckout, OpenCheckoutRequest) -> OpenCheckoutResponse = checkout;
    built_acts create_online_payment(op::CreateOnlinePayment, CreateOnlinePaymentRequest) -> CreateOnlinePaymentResponse = new_online;
    built_reads get_online_payment(op::GetOnlinePayment, GetOnlinePaymentRequest) -> GetOnlinePaymentResponse = online;
    built_acts cancel_online_payment(op::CancelOnlinePayment, CancelOnlinePaymentRequest) -> CancelOnlinePaymentResponse = end_online;
    built_acts refund_online_payment(op::RefundOnlinePayment, RefundOnlinePaymentRequest) -> RefundOnlinePaymentResponse = refund_order;
    built_acts set_status(op::SetStatus, SetStatusRequest) -> SetStatusResponse = put_status;
    built_acts close(op::Close, CloseRequest) -> CloseResponse = end_merchant;
    built_acts end_payout_account(op::EndPayoutAccount, EndPayoutAccountRequest) -> EndPayoutAccountResponse = end_destination;
}
