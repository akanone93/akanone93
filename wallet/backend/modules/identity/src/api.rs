// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sign-in as other modules see it: each operation of [`IdentityApi`] calls the function
//! that does it. No rule stands here.

use core::future::{Future, ready};

use kit_contract::{Admitted, DbStore, Halt, NoStore, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;
use pin::PinApi;

use crate::module::{Outside, SignIn};
use crate::{
    AddPasskeyRequest, AddPasskeyResponse, AddProofRequest, AddProofResponse,
    AnswerApprovalRequest, AnswerApprovalResponse, BlockAccessRequest, BlockAccessResponse,
    CancelPayerCodeRequest, CancelPayerCodeResponse, ChangePhoneRequest, ChangePhoneResponse,
    ChangePinRequest, ChangePinResponse, CompleteRecoveryRequest, CompleteRecoveryResponse,
    CompleteSignInRequest, CompleteSignInResponse, ConfirmPersonRequest, ConfirmPersonResponse,
    CreatePayerCodeRequest, CreatePayerCodeResponse, DecideRecoveryRequest, DecideRecoveryResponse,
    EndSessionRequest, EndSessionResponse, ExpectPersonRequest, ExpectPersonResponse,
    GetApprovalRequest, GetApprovalResponse, GetChallengeRequest, GetChallengeResponse,
    GetEvidenceRequest, GetEvidenceResponse, GetMonitorRequest, GetMonitorResponse,
    GetRecoveryRequest, GetRecoveryResponse, GetSecurityStateRequest, GetSecurityStateResponse,
    ListConfirmersRequest, ListConfirmersResponse, ListDevicesRequest, ListDevicesResponse,
    ListOpenApprovalsRequest, ListOpenApprovalsResponse, ListSecurityEventsRequest,
    ListSecurityEventsResponse, ListSessionsRequest, ListSessionsResponse, PrepareApprovalRequest,
    PrepareApprovalResponse, RedeemPayerCodeRequest, RedeemPayerCodeResponse,
    RegisterDeviceRequest, RegisterDeviceResponse, RemoveDeviceRequest, RemoveDeviceResponse,
    RemovePasskeyRequest, RemovePasskeyResponse, RenewTokenRequest, RenewTokenResponse,
    ReplaceKeyRequest, ReplaceKeyResponse, RequestSecondProofRequest, RequestSecondProofResponse,
    ScanWebCodeRequest, ScanWebCodeResponse, SendCodeRequest, SendCodeResponse,
    SetConfirmerRequest, SetConfirmerResponse, SetPinRequest, SetPinResponse, SignOutRequest,
    SignOutResponse, StartRecoveryRequest, StartRecoveryResponse, StartSignInRequest,
    StartSignInResponse, StartUssdSessionRequest, StartUssdSessionResponse, StopRecoveryRequest,
    StopRecoveryResponse, SwitchRoleRequest, SwitchRoleResponse, UnblockAccessRequest,
    UnblockAccessResponse, UnlockSessionRequest, UnlockSessionResponse, VerifyApprovalRequest,
    VerifyApprovalResponse, VerifyUssdPinRequest, VerifyUssdPinResponse, WatchEndedRequest,
    WatchEndedResponse,
};
use crate::{IdentityApi, IdentityError, op};

/// A read has changed nothing, so an end that nobody knows is a refusal of this call.
fn nothing_read(halt: Halt<IdentityError>) -> Refusal<IdentityError> {
    match halt {
        Halt::Module(error) => Refusal::Module(error),
        Halt::Passed(refused) => Refusal::Passed(refused),
        Halt::Unknown(_) => GeneralError::StoppedForSafety.into(),
    }
}

macro_rules! interface_of {
    (
        acts { $($act:ident($act_op:ident, $act_in:ident) -> $act_out:ident;)+ }
        reads { $($read:ident($read_op:ident, $read_in:ident) -> $read_out:ident;)+ }
    ) => {
        impl<P, O> IdentityApi for SignIn<P, O>
        where
            P: PinApi<Store = NoStore>,
            O: Outside,
        {
            type Store = DbStore;

            $(
                async fn $act(
                    &self,
                    ctx: &mut Context,
                    admitted: &Admitted<op::$act_op>,
                    request: $act_in,
                ) -> Result<$act_out, Halt<IdentityError>> {
                    // The function of the same name that is no part of the trait.
                    SignIn::$act(self, ctx, admitted, request).await
                }
            )+

            $(
                async fn $read(
                    &self,
                    ctx: &mut Context,
                    admitted: &Admitted<op::$read_op>,
                    request: $read_in,
                ) -> Result<$read_out, Refusal<IdentityError>> {
                    let done = SignIn::$read(self, ctx, admitted, request).await;
                    done.map_err(nothing_read)
                }
            )+

            async fn start_sign_in(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::StartSignIn>,
                request: StartSignInRequest,
            ) -> Result<StartSignInResponse, Refusal<IdentityError>> {
                SignIn::start_sign_in(self, tx, admitted, request).await
            }

            /// Not built: no registration begins (identity.md §14).
            fn set_pin(
                &self,
                _: &mut Context,
                _: &Admitted<op::SetPin>,
                _: SetPinRequest,
            ) -> impl Future<Output = Result<SetPinResponse, Halt<IdentityError>>> + Send {
                ready(Err(Refusal::from(GeneralError::FeatureDisabled).into()))
            }

            /// Not built: nothing gives the keys with their next change.
            fn get_monitor(
                &self,
                _: &mut Context,
                _: &Admitted<op::GetMonitor>,
                _: GetMonitorRequest,
            ) -> impl Future<Output = Result<GetMonitorResponse, Refusal<IdentityError>>> + Send
            {
                ready(Err(GeneralError::FeatureDisabled.into()))
            }
        }
    };
}

interface_of! {
    acts {
        add_proof(AddProof, AddProofRequest) -> AddProofResponse;
        complete_sign_in(CompleteSignIn, CompleteSignInRequest) -> CompleteSignInResponse;
        send_code(SendCode, SendCodeRequest) -> SendCodeResponse;
        get_challenge(GetChallenge, GetChallengeRequest) -> GetChallengeResponse;
        renew_token(RenewToken, RenewTokenRequest) -> RenewTokenResponse;
        unlock_session(UnlockSession, UnlockSessionRequest) -> UnlockSessionResponse;
        sign_out(SignOut, SignOutRequest) -> SignOutResponse;
        switch_role(SwitchRole, SwitchRoleRequest) -> SwitchRoleResponse;
        register_device(RegisterDevice, RegisterDeviceRequest) -> RegisterDeviceResponse;
        replace_key(ReplaceKey, ReplaceKeyRequest) -> ReplaceKeyResponse;
        remove_device(RemoveDevice, RemoveDeviceRequest) -> RemoveDeviceResponse;
        end_session(EndSession, EndSessionRequest) -> EndSessionResponse;
        change_pin(ChangePin, ChangePinRequest) -> ChangePinResponse;
        add_passkey(AddPasskey, AddPasskeyRequest) -> AddPasskeyResponse;
        remove_passkey(RemovePasskey, RemovePasskeyRequest) -> RemovePasskeyResponse;
        prepare_approval(PrepareApproval, PrepareApprovalRequest) -> PrepareApprovalResponse;
        request_second_proof(RequestSecondProof, RequestSecondProofRequest) -> RequestSecondProofResponse;
        answer_approval(AnswerApproval, AnswerApprovalRequest) -> AnswerApprovalResponse;
        verify_approval(VerifyApproval, VerifyApprovalRequest) -> VerifyApprovalResponse;
        get_evidence(GetEvidence, GetEvidenceRequest) -> GetEvidenceResponse;
        create_payer_code(CreatePayerCode, CreatePayerCodeRequest) -> CreatePayerCodeResponse;
        cancel_payer_code(CancelPayerCode, CancelPayerCodeRequest) -> CancelPayerCodeResponse;
        redeem_payer_code(RedeemPayerCode, RedeemPayerCodeRequest) -> RedeemPayerCodeResponse;
        scan_web_code(ScanWebCode, ScanWebCodeRequest) -> ScanWebCodeResponse;
        start_ussd_session(StartUssdSession, StartUssdSessionRequest) -> StartUssdSessionResponse;
        verify_ussd_pin(VerifyUssdPin, VerifyUssdPinRequest) -> VerifyUssdPinResponse;
        change_phone(ChangePhone, ChangePhoneRequest) -> ChangePhoneResponse;
        start_recovery(StartRecovery, StartRecoveryRequest) -> StartRecoveryResponse;
        stop_recovery(StopRecovery, StopRecoveryRequest) -> StopRecoveryResponse;
        confirm_person(ConfirmPerson, ConfirmPersonRequest) -> ConfirmPersonResponse;
        decide_recovery(DecideRecovery, DecideRecoveryRequest) -> DecideRecoveryResponse;
        complete_recovery(CompleteRecovery, CompleteRecoveryRequest) -> CompleteRecoveryResponse;
        block_access(BlockAccess, BlockAccessRequest) -> BlockAccessResponse;
        unblock_access(UnblockAccess, UnblockAccessRequest) -> UnblockAccessResponse;
        expect_person(ExpectPerson, ExpectPersonRequest) -> ExpectPersonResponse;
        set_confirmer(SetConfirmer, SetConfirmerRequest) -> SetConfirmerResponse;
    }
    reads {
        watch_ended(WatchEnded, WatchEndedRequest) -> WatchEndedResponse;
        list_devices(ListDevices, ListDevicesRequest) -> ListDevicesResponse;
        list_sessions(ListSessions, ListSessionsRequest) -> ListSessionsResponse;
        list_security_events(ListSecurityEvents, ListSecurityEventsRequest) -> ListSecurityEventsResponse;
        list_open_approvals(ListOpenApprovals, ListOpenApprovalsRequest) -> ListOpenApprovalsResponse;
        get_approval(GetApproval, GetApprovalRequest) -> GetApprovalResponse;
        get_recovery(GetRecovery, GetRecoveryRequest) -> GetRecoveryResponse;
        list_confirmers(ListConfirmers, ListConfirmersRequest) -> ListConfirmersResponse;
        get_security_state(GetSecurityState, GetSecurityStateRequest) -> GetSecurityStateResponse;
    }
}
