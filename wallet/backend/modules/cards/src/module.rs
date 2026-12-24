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
    ActivateRequest, ActivateResponse, AddDisputeEvidenceRequest, AddDisputeEvidenceResponse,
    AnswerOnlineApprovalRequest, AnswerOnlineApprovalResponse, BlockMerchantRequest,
    BlockMerchantResponse, BlockRequest, BlockResponse, CancelRequest, CancelResponse, CardApi,
    CardError, FreezeRequest, FreezeResponse, GetRequest, GetResponse, HandleAuthorisationRequest,
    HandleAuthorisationResponse, HandleClearingRequest, HandleClearingResponse,
    HandleDisputeChangeRequest, HandleDisputeChangeResponse, HandleOnlineApprovalRequestRequest,
    HandleOnlineApprovalRequestResponse, HandleReversalRequest, HandleReversalResponse,
    HandleStateChangeRequest, HandleStateChangeResponse, HandleTokenChangeRequest,
    HandleTokenChangeResponse, ListAuthorisationsRequest, ListAuthorisationsResponse,
    ListRecurringRequest, ListRecurringResponse, ListRequest, ListResponse, ListTokensRequest,
    ListTokensResponse, PrepareTopUpRequest, PrepareTopUpResponse, RaiseDisputeRequest,
    RaiseDisputeResponse, ReleaseActivationRequest, ReleaseActivationResponse, RemoveTokenRequest,
    RemoveTokenResponse, ReplaceRequest, ReplaceResponse, RequestRequest, RequestResponse,
    SetControlsRequest, SetControlsResponse, SetLimitsRequest, SetLimitsResponse,
    StartDetailsViewRequest, StartDetailsViewResponse, StartPinChangeRequest,
    StartPinChangeResponse, StartWalletProvisioningRequest, StartWalletProvisioningResponse,
    UnblockRequest, UnblockResponse, UnfreezeRequest, UnfreezeResponse, WithdrawDisputeRequest,
    WithdrawDisputeResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct CardModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<CardError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<CardError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<CardError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl CardApi for CardModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads list(op::List, ListRequest) -> ListResponse;
    reads get(op::Get, GetRequest) -> GetResponse;
    acts request(op::Request, RequestRequest) -> RequestResponse;
    acts activate(op::Activate, ActivateRequest) -> ActivateResponse;
    acts freeze(op::Freeze, FreezeRequest) -> FreezeResponse;
    acts unfreeze(op::Unfreeze, UnfreezeRequest) -> UnfreezeResponse;
    acts replace(op::Replace, ReplaceRequest) -> ReplaceResponse;
    acts cancel(op::Cancel, CancelRequest) -> CancelResponse;
    acts set_controls(op::SetControls, SetControlsRequest) -> SetControlsResponse;
    acts set_limits(op::SetLimits, SetLimitsRequest) -> SetLimitsResponse;
    reads start_pin_change(op::StartPinChange, StartPinChangeRequest) -> StartPinChangeResponse;
    reads start_details_view(op::StartDetailsView, StartDetailsViewRequest) -> StartDetailsViewResponse;
    acts start_wallet_provisioning(op::StartWalletProvisioning, StartWalletProvisioningRequest) -> StartWalletProvisioningResponse;
    reads list_tokens(op::ListTokens, ListTokensRequest) -> ListTokensResponse;
    reads list_authorisations(op::ListAuthorisations, ListAuthorisationsRequest) -> ListAuthorisationsResponse;
    acts remove_token(op::RemoveToken, RemoveTokenRequest) -> RemoveTokenResponse;
    reads list_recurring(op::ListRecurring, ListRecurringRequest) -> ListRecurringResponse;
    writes block_merchant(op::BlockMerchant, BlockMerchantRequest) -> BlockMerchantResponse;
    acts answer_online_approval(op::AnswerOnlineApproval, AnswerOnlineApprovalRequest) -> AnswerOnlineApprovalResponse;
    acts raise_dispute(op::RaiseDispute, RaiseDisputeRequest) -> RaiseDisputeResponse;
    acts add_dispute_evidence(op::AddDisputeEvidence, AddDisputeEvidenceRequest) -> AddDisputeEvidenceResponse;
    acts withdraw_dispute(op::WithdrawDispute, WithdrawDisputeRequest) -> WithdrawDisputeResponse;
    acts prepare_top_up(op::PrepareTopUp, PrepareTopUpRequest) -> PrepareTopUpResponse;
    acts block(op::Block, BlockRequest) -> BlockResponse;
    writes release_activation(op::ReleaseActivation, ReleaseActivationRequest) -> ReleaseActivationResponse;
    acts unblock(op::Unblock, UnblockRequest) -> UnblockResponse;
    acts handle_authorisation(op::HandleAuthorisation, HandleAuthorisationRequest) -> HandleAuthorisationResponse;
    acts handle_reversal(op::HandleReversal, HandleReversalRequest) -> HandleReversalResponse;
    acts handle_clearing(op::HandleClearing, HandleClearingRequest) -> HandleClearingResponse;
    acts handle_online_approval_request(op::HandleOnlineApprovalRequest, HandleOnlineApprovalRequestRequest) -> HandleOnlineApprovalRequestResponse;
    writes handle_state_change(op::HandleStateChange, HandleStateChangeRequest) -> HandleStateChangeResponse;
    acts handle_token_change(op::HandleTokenChange, HandleTokenChangeRequest) -> HandleTokenChangeResponse;
    acts handle_dispute_change(op::HandleDisputeChange, HandleDisputeChangeRequest) -> HandleDisputeChangeResponse;
}
