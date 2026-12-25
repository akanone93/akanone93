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
    AcceptInvitationRequest, AcceptInvitationResponse, AddCommentRequest, AddCommentResponse,
    AddSupplierRequest, AddSupplierResponse, AddUserRequest, AddUserResponse,
    ApiCreatePaymentRequest, ApiCreatePaymentResponse, ApiGetStatusRequest, ApiGetStatusResponse,
    ApiUploadFileRequest, ApiUploadFileResponse, BusinessApi, BusinessError, CancelInvoiceRequest,
    CancelInvoiceResponse, ChangeCollectionRequest, ChangeCollectionResponse, ChangeInvoiceRequest,
    ChangeInvoiceResponse, ChangeSupplierRequest, ChangeSupplierResponse, ChangeUserRequest,
    ChangeUserResponse, CheckFileRequest, CheckFileResponse, CloseCollectionRequest,
    CloseCollectionResponse, ConfirmSupplierRequest, ConfirmSupplierResponse, ConfirmUsersRequest,
    ConfirmUsersResponse, CorrectLineRequest, CorrectLineResponse, CreateCollectionRequest,
    CreateCollectionResponse, CreateCreditNoteRequest, CreateCreditNoteResponse,
    CreateInvoiceRequest, CreateInvoiceResponse, CreateTechnicalUserRequest,
    CreateTechnicalUserResponse, DecideApprovalRequest, DecideApprovalResponse,
    DecideChangeRequest, DecideChangeResponse, GetAccountRequest, GetAccountResponse,
    GetAuditRequest, GetAuditResponse, GetCollectionRequest, GetCollectionResponse,
    GetExportRequest, GetExportResponse, GetFileRequest, GetFileResponse, GetInvoiceRequest,
    GetInvoiceResponse, GetOrderRequest, GetOrderResponse, GetPositionRequest, GetPositionResponse,
    ListAccountsRequest, ListAccountsResponse, ListChangesRequest, ListChangesResponse,
    ListCollectionsRequest, ListCollectionsResponse, ListDeliveriesRequest, ListDeliveriesResponse,
    ListFilesRequest, ListFilesResponse, ListInvoicesRequest, ListInvoicesResponse,
    ListOrdersRequest, ListOrdersResponse, ListSignInsRequest, ListSignInsResponse,
    ListSuppliersRequest, ListSuppliersResponse, ListTechnicalUsersRequest,
    ListTechnicalUsersResponse, ListUnmatchedRequest, ListUnmatchedResponse, ListUsersRequest,
    ListUsersResponse, ListWaitingRequest, ListWaitingResponse, MatchPaymentRequest,
    MatchPaymentResponse, OpenInvoiceRequest, OpenInvoiceResponse, PreparePaymentRequest,
    PreparePaymentResponse, RemoveSupplierRequest, RemoveSupplierResponse, RemoveUserRequest,
    RemoveUserResponse, RepeatFailedLinesRequest, RepeatFailedLinesResponse, RequestClosureRequest,
    RequestClosureResponse, RequestExportRequest, RequestExportResponse, ResetAdministratorRequest,
    ResetAdministratorResponse, RevokeTechnicalUserRequest, RevokeTechnicalUserResponse,
    SendInvoiceRequest, SendInvoiceResponse, SetAccountStatusRequest, SetAccountStatusResponse,
    SetAlertFloorRequest, SetAlertFloorResponse, SetDeliveryRequest, SetDeliveryResponse,
    SetOptionsRequest, SetOptionsResponse, SetRulesRequest, SetRulesResponse, SetSubstituteRequest,
    SetSubstituteResponse, StopFileRequest, StopFileResponse, SubmitFileRequest,
    SubmitFileResponse, SuspendUserRequest, SuspendUserResponse, TryRulesRequest, TryRulesResponse,
    UploadFileRequest, UploadFileResponse, WithdrawChangeRequest, WithdrawChangeResponse,
    WithdrawOrderRequest, WithdrawOrderResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct BusinessModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<BusinessError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<BusinessError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<BusinessError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl BusinessApi for BusinessModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads list_accounts(op::ListAccounts, ListAccountsRequest) -> ListAccountsResponse;
    reads get_account(op::GetAccount, GetAccountRequest) -> GetAccountResponse;
    reads list_users(op::ListUsers, ListUsersRequest) -> ListUsersResponse;
    reads get_audit(op::GetAudit, GetAuditRequest) -> GetAuditResponse;
    reads list_sign_ins(op::ListSignIns, ListSignInsRequest) -> ListSignInsResponse;
    writes add_user(op::AddUser, AddUserRequest) -> AddUserResponse;
    writes change_user(op::ChangeUser, ChangeUserRequest) -> ChangeUserResponse;
    writes remove_user(op::RemoveUser, RemoveUserRequest) -> RemoveUserResponse;
    writes set_substitute(op::SetSubstitute, SetSubstituteRequest) -> SetSubstituteResponse;
    writes suspend_user(op::SuspendUser, SuspendUserRequest) -> SuspendUserResponse;
    writes confirm_users(op::ConfirmUsers, ConfirmUsersRequest) -> ConfirmUsersResponse;
    writes set_options(op::SetOptions, SetOptionsRequest) -> SetOptionsResponse;
    acts accept_invitation(op::AcceptInvitation, AcceptInvitationRequest) -> AcceptInvitationResponse;
    reads try_rules(op::TryRules, TryRulesRequest) -> TryRulesResponse;
    writes set_rules(op::SetRules, SetRulesRequest) -> SetRulesResponse;
    acts decide_change(op::DecideChange, DecideChangeRequest) -> DecideChangeResponse;
    writes withdraw_change(op::WithdrawChange, WithdrawChangeRequest) -> WithdrawChangeResponse;
    acts prepare_payment(op::PreparePayment, PreparePaymentRequest) -> PreparePaymentResponse;
    reads list_waiting(op::ListWaiting, ListWaitingRequest) -> ListWaitingResponse;
    reads list_orders(op::ListOrders, ListOrdersRequest) -> ListOrdersResponse;
    reads get_order(op::GetOrder, GetOrderRequest) -> GetOrderResponse;
    reads list_changes(op::ListChanges, ListChangesRequest) -> ListChangesResponse;
    acts decide_approval(op::DecideApproval, DecideApprovalRequest) -> DecideApprovalResponse;
    acts withdraw_order(op::WithdrawOrder, WithdrawOrderRequest) -> WithdrawOrderResponse;
    writes add_comment(op::AddComment, AddCommentRequest) -> AddCommentResponse;
    acts upload_file(op::UploadFile, UploadFileRequest) -> UploadFileResponse;
    acts check_file(op::CheckFile, CheckFileRequest) -> CheckFileResponse;
    acts correct_line(op::CorrectLine, CorrectLineRequest) -> CorrectLineResponse;
    acts submit_file(op::SubmitFile, SubmitFileRequest) -> SubmitFileResponse;
    acts stop_file(op::StopFile, StopFileRequest) -> StopFileResponse;
    writes repeat_failed_lines(op::RepeatFailedLines, RepeatFailedLinesRequest) -> RepeatFailedLinesResponse;
    reads list_files(op::ListFiles, ListFilesRequest) -> ListFilesResponse;
    reads get_file(op::GetFile, GetFileRequest) -> GetFileResponse;
    reads list_suppliers(op::ListSuppliers, ListSuppliersRequest) -> ListSuppliersResponse;
    acts add_supplier(op::AddSupplier, AddSupplierRequest) -> AddSupplierResponse;
    acts change_supplier(op::ChangeSupplier, ChangeSupplierRequest) -> ChangeSupplierResponse;
    acts remove_supplier(op::RemoveSupplier, RemoveSupplierRequest) -> RemoveSupplierResponse;
    writes confirm_supplier(op::ConfirmSupplier, ConfirmSupplierRequest) -> ConfirmSupplierResponse;
    reads list_invoices(op::ListInvoices, ListInvoicesRequest) -> ListInvoicesResponse;
    reads get_invoice(op::GetInvoice, GetInvoiceRequest) -> GetInvoiceResponse;
    reads list_unmatched(op::ListUnmatched, ListUnmatchedRequest) -> ListUnmatchedResponse;
    writes create_invoice(op::CreateInvoice, CreateInvoiceRequest) -> CreateInvoiceResponse;
    writes change_invoice(op::ChangeInvoice, ChangeInvoiceRequest) -> ChangeInvoiceResponse;
    acts send_invoice(op::SendInvoice, SendInvoiceRequest) -> SendInvoiceResponse;
    acts cancel_invoice(op::CancelInvoice, CancelInvoiceRequest) -> CancelInvoiceResponse;
    acts create_credit_note(op::CreateCreditNote, CreateCreditNoteRequest) -> CreateCreditNoteResponse;
    writes match_payment(op::MatchPayment, MatchPaymentRequest) -> MatchPaymentResponse;
    reads open_invoice(op::OpenInvoice, OpenInvoiceRequest) -> OpenInvoiceResponse;
    writes create_collection(op::CreateCollection, CreateCollectionRequest) -> CreateCollectionResponse;
    writes change_collection(op::ChangeCollection, ChangeCollectionRequest) -> ChangeCollectionResponse;
    writes close_collection(op::CloseCollection, CloseCollectionRequest) -> CloseCollectionResponse;
    reads list_collections(op::ListCollections, ListCollectionsRequest) -> ListCollectionsResponse;
    reads get_collection(op::GetCollection, GetCollectionRequest) -> GetCollectionResponse;
    writes request_export(op::RequestExport, RequestExportRequest) -> RequestExportResponse;
    reads get_export(op::GetExport, GetExportRequest) -> GetExportResponse;
    writes set_delivery(op::SetDelivery, SetDeliveryRequest) -> SetDeliveryResponse;
    writes create_technical_user(op::CreateTechnicalUser, CreateTechnicalUserRequest) -> CreateTechnicalUserResponse;
    writes revoke_technical_user(op::RevokeTechnicalUser, RevokeTechnicalUserRequest) -> RevokeTechnicalUserResponse;
    reads list_deliveries(op::ListDeliveries, ListDeliveriesRequest) -> ListDeliveriesResponse;
    reads list_technical_users(op::ListTechnicalUsers, ListTechnicalUsersRequest) -> ListTechnicalUsersResponse;
    acts api_create_payment(op::ApiCreatePayment, ApiCreatePaymentRequest) -> ApiCreatePaymentResponse;
    acts api_upload_file(op::ApiUploadFile, ApiUploadFileRequest) -> ApiUploadFileResponse;
    reads api_get_status(op::ApiGetStatus, ApiGetStatusRequest) -> ApiGetStatusResponse;
    reads get_position(op::GetPosition, GetPositionRequest) -> GetPositionResponse;
    writes set_alert_floor(op::SetAlertFloor, SetAlertFloorRequest) -> SetAlertFloorResponse;
    acts request_closure(op::RequestClosure, RequestClosureRequest) -> RequestClosureResponse;
    writes set_account_status(op::SetAccountStatus, SetAccountStatusRequest) -> SetAccountStatusResponse;
    acts reset_administrator(op::ResetAdministrator, ResetAdministratorRequest) -> ResetAdministratorResponse;
}
