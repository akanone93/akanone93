// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One that is not built yet answers `FeatureDisabled`.

use std::sync::Arc;

use kit_contract::{Admitted, Caller, DbStore, Halt, Refusal, Store, Wire};
use kit_db::{Cause, Context, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{Clock, Instant, PartyId, Random};

use crate::ports::{Alerts, CardProcessor, Configuration, Movements, Parties, Products, Settings};
use crate::store::Fault;
use crate::text::holds_card_number;
use crate::{CardApi, CardError, op};

/// The parts that the module is built from.
pub struct Parts {
    /// The card processor.
    pub processor: Arc<dyn CardProcessor>,
    /// What `parties` knows.
    pub parties: Arc<dyn Parties>,
    /// The offer of the institution.
    pub products: Arc<dyn Products>,
    /// The port to `movement`.
    pub money: Arc<dyn Movements>,
    /// Where alerts go.
    pub alerts: Arc<dyn Alerts>,
    /// The settings.
    pub configuration: Arc<dyn Configuration>,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// Random values for new IDs.
    pub random: Arc<dyn Random>,
}

/// The module over its database.
#[derive(Clone)]
pub struct CardModule {
    pub(crate) parts: Arc<Parts>,
}

impl core::fmt::Debug for CardModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CardModule")
    }
}

impl CardModule {
    /// The module over these parts.
    #[must_use]
    pub fn new(parts: Parts) -> Self {
        Self {
            parts: Arc::new(parts),
        }
    }

    pub(crate) fn now(&self) -> Instant {
        self.parts.clock.now()
    }

    pub(crate) fn now_ms(&self) -> i64 {
        self.now().unix_millis()
    }

    pub(crate) fn settings(&self) -> Settings {
        self.parts.configuration.settings()
    }
}

/// Runs work in one transaction that writes; a fault rolls everything back.
pub(crate) async fn transaction<'env, T, F>(
    ctx: &mut Context,
    operation: &'static str,
    work: F,
) -> Result<T, Fault>
where
    F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, T, Fault> + Send,
{
    ctx.transaction_boxed(Cause::operation(operation), work)
        .await
}

/// The request as written, refused where it holds what looks like a card number (`CRD-001`).
pub(crate) fn clean(request: &impl Wire) -> Result<serde_json::Value, Fault> {
    let written = request.write();
    if holds_card_number(&written) {
        return Err(GeneralError::InvalidRequest { field: "text" }.into());
    }
    Ok(written)
}

/// The person who is signed in. A module that hands a person on is not one.
pub(crate) fn person<O: kit_contract::Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let party = admitted.principal().party();
    party.ok_or(Fault::General(GeneralError::NotAllowed))
}

pub(crate) fn is_staff<O: kit_contract::Declared>(admitted: &Admitted<O>) -> bool {
    admitted.principal().caller() == Caller::Staff
}

pub(crate) fn connector<O: kit_contract::Declared>(admitted: &Admitted<O>) -> String {
    admitted.principal().name()
}

macro_rules! built {
    (reads $method:ident($op:ident, $request:ident) -> $answer:ident = $call:ident) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::$op>,
            request: crate::$request,
        ) -> Result<crate::$answer, Refusal<CardError>> {
            clean(&request)?;
            Ok(self.$call(ctx, admitted, request).await?)
        }
    };
    (writes $method:ident($op:ident, $request:ident) -> $answer:ident = $call:ident) => {
        async fn $method(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::$op>,
            request: crate::$request,
        ) -> Result<crate::$answer, Refusal<CardError>> {
            clean(&request)?;
            Ok(self.$call(tx, admitted, request).await?)
        }
    };
    (acts $method:ident($op:ident, $request:ident) -> $answer:ident = $call:ident) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::$op>,
            request: crate::$request,
        ) -> Result<crate::$answer, Halt<CardError>> {
            clean(&request)?;
            Ok(self.$call(ctx, admitted, request).await?)
        }
    };
}

macro_rules! later {
    (reads $method:ident($op:ident, $request:ident) -> $answer:ident) => {
        later!(@ $method, Context, $op, $request, $answer, Refusal<CardError>);
    };
    (writes $method:ident($op:ident, $request:ident) -> $answer:ident) => {
        later!(@ $method, <DbStore as Store>::Transaction<'_>, $op, $request, $answer,
            Refusal<CardError>);
    };
    (acts $method:ident($op:ident, $request:ident) -> $answer:ident) => {
        later!(@ $method, Context, $op, $request, $answer, Halt<CardError>);
    };
    (@ $method:ident, $context:ty, $op:ident, $request:ident, $answer:ident, $error:ty) => {
        async fn $method(
            &self,
            _: &mut $context,
            _: &Admitted<op::$op>,
            request: crate::$request,
        ) -> Result<crate::$answer, $error> {
            clean(&request)?;
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

#[allow(
    clippy::unused_async_trait_impl,
    reason = "the operations of later steps await nothing"
)]
impl CardApi for CardModule {
    type Store = DbStore;

    built!(reads list(List, ListRequest) -> ListResponse = list_cards);
    built!(reads get(Get, GetRequest) -> GetResponse = get_card);
    built!(acts request(Request, RequestRequest) -> RequestResponse = request_card);
    built!(acts activate(Activate, ActivateRequest) -> ActivateResponse = activate_card);
    built!(acts freeze(Freeze, FreezeRequest) -> FreezeResponse = freeze_card);
    built!(acts unfreeze(Unfreeze, UnfreezeRequest) -> UnfreezeResponse = unfreeze_card);
    built!(acts replace(Replace, ReplaceRequest) -> ReplaceResponse = replace_card);
    built!(acts cancel(Cancel, CancelRequest) -> CancelResponse = cancel_card);
    built!(acts set_controls(SetControls, SetControlsRequest) -> SetControlsResponse = change_controls);
    built!(acts set_limits(SetLimits, SetLimitsRequest) -> SetLimitsResponse = change_limits);
    built!(reads start_pin_change(StartPinChange, StartPinChangeRequest)
        -> StartPinChangeResponse = pin_session);
    built!(reads start_details_view(StartDetailsView, StartDetailsViewRequest)
        -> StartDetailsViewResponse = details_session);
    built!(acts start_wallet_provisioning(StartWalletProvisioning, StartWalletProvisioningRequest) -> StartWalletProvisioningResponse = provision);
    built!(reads list_tokens(ListTokens, ListTokensRequest) -> ListTokensResponse = tokens_of);
    built!(reads list_authorisations(ListAuthorisations, ListAuthorisationsRequest)
        -> ListAuthorisationsResponse = authorisations);
    built!(acts remove_token(RemoveToken, RemoveTokenRequest) -> RemoveTokenResponse = remove_token_of);
    built!(reads list_recurring(ListRecurring, ListRecurringRequest) -> ListRecurringResponse = recurring);
    built!(writes block_merchant(BlockMerchant, BlockMerchantRequest) -> BlockMerchantResponse = block_shop);
    built!(acts answer_online_approval(AnswerOnlineApproval, AnswerOnlineApprovalRequest) -> AnswerOnlineApprovalResponse = answer_online);
    later!(acts raise_dispute(RaiseDispute, RaiseDisputeRequest) -> RaiseDisputeResponse);
    later!(acts add_dispute_evidence(AddDisputeEvidence, AddDisputeEvidenceRequest)
        -> AddDisputeEvidenceResponse);
    later!(acts withdraw_dispute(WithdrawDispute, WithdrawDisputeRequest)
        -> WithdrawDisputeResponse);
    later!(acts prepare_top_up(PrepareTopUp, PrepareTopUpRequest) -> PrepareTopUpResponse);
    built!(acts block(Block, BlockRequest) -> BlockResponse = block_card);
    built!(writes release_activation(ReleaseActivation, ReleaseActivationRequest)
        -> ReleaseActivationResponse = release_activation_of);
    built!(acts unblock(Unblock, UnblockRequest) -> UnblockResponse = unblock_card);
    built!(acts handle_authorisation(HandleAuthorisation, HandleAuthorisationRequest)
        -> HandleAuthorisationResponse = authorise);
    built!(acts handle_reversal(HandleReversal, HandleReversalRequest)
        -> HandleReversalResponse = reverse);
    built!(acts handle_clearing(HandleClearing, HandleClearingRequest)
        -> HandleClearingResponse = clear);
    built!(acts handle_online_approval_request(HandleOnlineApprovalRequest, HandleOnlineApprovalRequestRequest) -> HandleOnlineApprovalRequestResponse = online_request);
    built!(writes handle_state_change(HandleStateChange, HandleStateChangeRequest)
        -> HandleStateChangeResponse = state_report);
    built!(acts handle_token_change(HandleTokenChange, HandleTokenChangeRequest) -> HandleTokenChangeResponse = token_change);
    later!(acts handle_dispute_change(HandleDisputeChange, HandleDisputeChangeRequest)
        -> HandleDisputeChangeResponse);
}
