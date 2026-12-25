// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface as a thin list. A built operation is carried out by the function of the same
//! name with `do_` in front, in the file of its part; one of a later part answers
//! `FeatureDisabled`.

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::fault::refusal;
use crate::{
    AcceptInvitationRequest, AcceptInvitationResponse, AddCommentRequest, AddCommentResponse,
    AddSupplierRequest, AddSupplierResponse, AddUserRequest, AddUserResponse,
    ApiCreatePaymentRequest, ApiCreatePaymentResponse, ApiGetStatusRequest, ApiGetStatusResponse,
    ApiUploadFileRequest, ApiUploadFileResponse, BusinessApi, BusinessError, BusinessModule,
    CancelInvoiceRequest, CancelInvoiceResponse, ChangeCollectionRequest, ChangeCollectionResponse,
    ChangeInvoiceRequest, ChangeInvoiceResponse, ChangeSupplierRequest, ChangeSupplierResponse,
    ChangeUserRequest, ChangeUserResponse, CheckFileRequest, CheckFileResponse,
    CloseCollectionRequest, CloseCollectionResponse, ConfirmSupplierRequest,
    ConfirmSupplierResponse, ConfirmUsersRequest, ConfirmUsersResponse, CorrectLineRequest,
    CorrectLineResponse, CreateCollectionRequest, CreateCollectionResponse,
    CreateCreditNoteRequest, CreateCreditNoteResponse, CreateInvoiceRequest, CreateInvoiceResponse,
    CreateTechnicalUserRequest, CreateTechnicalUserResponse, DecideApprovalRequest,
    DecideApprovalResponse, DecideChangeRequest, DecideChangeResponse, GetAccountRequest,
    GetAccountResponse, GetAuditRequest, GetAuditResponse, GetCollectionRequest,
    GetCollectionResponse, GetExportRequest, GetExportResponse, GetFileRequest, GetFileResponse,
    GetInvoiceRequest, GetInvoiceResponse, GetOrderRequest, GetOrderResponse, GetPositionRequest,
    GetPositionResponse, ListAccountsRequest, ListAccountsResponse, ListChangesRequest,
    ListChangesResponse, ListCollectionsRequest, ListCollectionsResponse, ListDeliveriesRequest,
    ListDeliveriesResponse, ListFilesRequest, ListFilesResponse, ListInvoicesRequest,
    ListInvoicesResponse, ListOrdersRequest, ListOrdersResponse, ListSignInsRequest,
    ListSignInsResponse, ListSuppliersRequest, ListSuppliersResponse, ListTechnicalUsersRequest,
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

macro_rules! built {
    (reads $method:ident, $inner:ident, $op:ident, $req:ident, $res:ident) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::$op>,
            request: $req,
        ) -> Result<$res, Refusal<BusinessError>> {
            self.$inner(ctx, admitted, request).await.map_err(refusal)
        }
    };
    (writes $method:ident, $inner:ident, $op:ident, $req:ident, $res:ident) => {
        async fn $method(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::$op>,
            request: $req,
        ) -> Result<$res, Refusal<BusinessError>> {
            self.$inner(tx, admitted, request).await.map_err(refusal)
        }
    };
    (acts $method:ident, $inner:ident, $op:ident, $req:ident, $res:ident) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::$op>,
            request: $req,
        ) -> Result<$res, Halt<BusinessError>> {
            self.$inner(ctx, admitted, request).await
        }
    };
}

macro_rules! unbuilt {
    (reads $method:ident, $op:ident, $req:ident, $res:ident) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<op::$op>,
            _: $req,
        ) -> Result<$res, Refusal<BusinessError>> {
            Err(GeneralError::FeatureDisabled.into())
        }
    };
    (writes $method:ident, $op:ident, $req:ident, $res:ident) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<op::$op>,
            _: $req,
        ) -> Result<$res, Refusal<BusinessError>> {
            Err(GeneralError::FeatureDisabled.into())
        }
    };
    (acts $method:ident, $op:ident, $req:ident, $res:ident) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<op::$op>,
            _: $req,
        ) -> Result<$res, Halt<BusinessError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! api {
    (built { $($e:ident $m:ident / $inner:ident($o:ident, $rq:ident) -> $rs:ident;)+ }
     later { $($le:ident $lm:ident($lo:ident, $lrq:ident) -> $lrs:ident;)+ }) => {
        #[expect(
            clippy::unused_async_trait_impl,
            reason = "the unbuilt operations await nothing"
        )]
        impl BusinessApi for BusinessModule {
            type Store = DbStore;

            $(built!($e $m, $inner, $o, $rq, $rs);)+
            $(unbuilt!($le $lm, $lo, $lrq, $lrs);)+
        }
    };
}

api! {
    built {
    reads list_accounts / do_list_accounts(ListAccounts, ListAccountsRequest) -> ListAccountsResponse;
    reads get_account / do_get_account(GetAccount, GetAccountRequest) -> GetAccountResponse;
    reads list_users / do_list_users(ListUsers, ListUsersRequest) -> ListUsersResponse;
    writes add_user / do_add_user(AddUser, AddUserRequest) -> AddUserResponse;
    writes change_user / do_change_user(ChangeUser, ChangeUserRequest) -> ChangeUserResponse;
    writes remove_user / do_remove_user(RemoveUser, RemoveUserRequest) -> RemoveUserResponse;
    writes suspend_user / do_suspend_user(SuspendUser, SuspendUserRequest) -> SuspendUserResponse;
    acts accept_invitation / do_accept_invitation(AcceptInvitation, AcceptInvitationRequest) -> AcceptInvitationResponse;
    acts decide_change / do_decide_change(DecideChange, DecideChangeRequest) -> DecideChangeResponse;
    writes withdraw_change / do_withdraw_change(WithdrawChange, WithdrawChangeRequest) -> WithdrawChangeResponse;
    reads list_changes / do_list_changes(ListChanges, ListChangesRequest) -> ListChangesResponse;
    writes create_technical_user / do_create_technical_user(CreateTechnicalUser, CreateTechnicalUserRequest) -> CreateTechnicalUserResponse;
    writes revoke_technical_user / do_revoke_technical_user(RevokeTechnicalUser, RevokeTechnicalUserRequest) -> RevokeTechnicalUserResponse;
    reads list_technical_users / do_list_technical_users(ListTechnicalUsers, ListTechnicalUsersRequest) -> ListTechnicalUsersResponse;
    acts api_create_payment / do_api_create_payment(ApiCreatePayment, ApiCreatePaymentRequest) -> ApiCreatePaymentResponse;
    reads api_get_status / do_api_get_status(ApiGetStatus, ApiGetStatusRequest) -> ApiGetStatusResponse;
    writes set_account_status / do_set_account_status(SetAccountStatus, SetAccountStatusRequest) -> SetAccountStatusResponse;
    acts reset_administrator / do_reset_administrator(ResetAdministrator, ResetAdministratorRequest) -> ResetAdministratorResponse;
    acts decide_approval / do_decide_approval(DecideApproval, DecideApprovalRequest) -> DecideApprovalResponse;
    acts withdraw_order / do_withdraw_order(WithdrawOrder, WithdrawOrderRequest) -> WithdrawOrderResponse;
    writes add_comment / do_add_comment(AddComment, AddCommentRequest) -> AddCommentResponse;
    acts prepare_payment / do_prepare_payment(PreparePayment, PreparePaymentRequest) -> PreparePaymentResponse;
    reads list_waiting / do_list_waiting(ListWaiting, ListWaitingRequest) -> ListWaitingResponse;
    reads list_orders / do_list_orders(ListOrders, ListOrdersRequest) -> ListOrdersResponse;
    reads get_order / do_get_order(GetOrder, GetOrderRequest) -> GetOrderResponse;
    reads list_suppliers / do_list_suppliers(ListSuppliers, ListSuppliersRequest) -> ListSuppliersResponse;
    acts add_supplier / do_add_supplier(AddSupplier, AddSupplierRequest) -> AddSupplierResponse;
    acts change_supplier / do_change_supplier(ChangeSupplier, ChangeSupplierRequest) -> ChangeSupplierResponse;
    acts remove_supplier / do_remove_supplier(RemoveSupplier, RemoveSupplierRequest) -> RemoveSupplierResponse;
    writes confirm_supplier / do_confirm_supplier(ConfirmSupplier, ConfirmSupplierRequest) -> ConfirmSupplierResponse;
    reads try_rules / do_try_rules(TryRules, TryRulesRequest) -> TryRulesResponse;
    writes set_rules / do_set_rules(SetRules, SetRulesRequest) -> SetRulesResponse;
    writes set_substitute / do_set_substitute(SetSubstitute, SetSubstituteRequest) -> SetSubstituteResponse;
    writes set_options / do_set_options(SetOptions, SetOptionsRequest) -> SetOptionsResponse;
    reads list_invoices / do_list_invoices(ListInvoices, ListInvoicesRequest) -> ListInvoicesResponse;
    reads get_invoice / do_get_invoice(GetInvoice, GetInvoiceRequest) -> GetInvoiceResponse;
    reads list_unmatched / do_list_unmatched(ListUnmatched, ListUnmatchedRequest) -> ListUnmatchedResponse;
    writes create_invoice / do_create_invoice(CreateInvoice, CreateInvoiceRequest) -> CreateInvoiceResponse;
    writes change_invoice / do_change_invoice(ChangeInvoice, ChangeInvoiceRequest) -> ChangeInvoiceResponse;
    acts send_invoice / do_send_invoice(SendInvoice, SendInvoiceRequest) -> SendInvoiceResponse;
    acts cancel_invoice / do_cancel_invoice(CancelInvoice, CancelInvoiceRequest) -> CancelInvoiceResponse;
    acts create_credit_note / do_create_credit_note(CreateCreditNote, CreateCreditNoteRequest) -> CreateCreditNoteResponse;
    writes match_payment / do_match_payment(MatchPayment, MatchPaymentRequest) -> MatchPaymentResponse;
    reads open_invoice / do_open_invoice(OpenInvoice, OpenInvoiceRequest) -> OpenInvoiceResponse;
    writes create_collection / do_create_collection(CreateCollection, CreateCollectionRequest) -> CreateCollectionResponse;
    writes change_collection / do_change_collection(ChangeCollection, ChangeCollectionRequest) -> ChangeCollectionResponse;
    writes close_collection / do_close_collection(CloseCollection, CloseCollectionRequest) -> CloseCollectionResponse;
    reads list_collections / do_list_collections(ListCollections, ListCollectionsRequest) -> ListCollectionsResponse;
    reads get_collection / do_get_collection(GetCollection, GetCollectionRequest) -> GetCollectionResponse;
    writes request_export / do_request_export(RequestExport, RequestExportRequest) -> RequestExportResponse;
    reads get_export / do_get_export(GetExport, GetExportRequest) -> GetExportResponse;
    writes set_delivery / do_set_delivery(SetDelivery, SetDeliveryRequest) -> SetDeliveryResponse;
    reads list_deliveries / do_list_deliveries(ListDeliveries, ListDeliveriesRequest) -> ListDeliveriesResponse;
    reads get_position / do_get_position(GetPosition, GetPositionRequest) -> GetPositionResponse;
    writes set_alert_floor / do_set_alert_floor(SetAlertFloor, SetAlertFloorRequest) -> SetAlertFloorResponse;
    acts upload_file / do_upload_file(UploadFile, UploadFileRequest) -> UploadFileResponse;
    acts check_file / do_check_file(CheckFile, CheckFileRequest) -> CheckFileResponse;
    acts correct_line / do_correct_line(CorrectLine, CorrectLineRequest) -> CorrectLineResponse;
    acts submit_file / do_submit_file(SubmitFile, SubmitFileRequest) -> SubmitFileResponse;
    reads list_files / do_list_files(ListFiles, ListFilesRequest) -> ListFilesResponse;
    reads get_file / do_get_file(GetFile, GetFileRequest) -> GetFileResponse;
    acts stop_file / do_stop_file(StopFile, StopFileRequest) -> StopFileResponse;
    writes repeat_failed_lines / do_repeat_failed_lines(RepeatFailedLines, RepeatFailedLinesRequest) -> RepeatFailedLinesResponse;
    reads get_audit / do_get_audit(GetAudit, GetAuditRequest) -> GetAuditResponse;
    reads list_sign_ins / do_list_sign_ins(ListSignIns, ListSignInsRequest) -> ListSignInsResponse;
    writes confirm_users / do_confirm_users(ConfirmUsers, ConfirmUsersRequest) -> ConfirmUsersResponse;
    acts request_closure / do_request_closure(RequestClosure, RequestClosureRequest) -> RequestClosureResponse;
    }
    later {
    // Suppliers, invoices and collections are built.
    // Exports, position, company software, security and closing.
    acts api_upload_file(ApiUploadFile, ApiUploadFileRequest) -> ApiUploadFileResponse;
    }
}
