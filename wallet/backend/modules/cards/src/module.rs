// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations.

use std::sync::Arc;

use kit_contract::{Admitted, Caller, DbStore, Halt, Refusal, Store, Wire};
use kit_db::{Cause, Context, Tx, Work};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Clock, Instant, PartyId, Random};

use crate::ports::{
    Alerts, CardProcessor, CashMoney, Configuration, Movements, Parties, Products, Rates, Settings,
};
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
    /// The part of `movement` in cash with a code.
    pub cash: Arc<dyn CashMoney>,
    /// The key of the codes, which serves for nothing else.
    pub code_key: [u8; 32],
    /// The mid rates of the institution.
    pub rates: Arc<dyn Rates>,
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
    pub(crate) boundaries: Boundaries,
}

impl core::fmt::Debug for CardModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CardModule")
    }
}

impl CardModule {
    /// Hands the module boundaries that tell a test of each step (`VER-050`).
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// The module over these parts.
    #[must_use]
    pub fn new(parts: Parts) -> Self {
        Self {
            parts: Arc::new(parts),
            boundaries: Boundaries::default(),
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
    boundaries: &Boundaries,
    ctx: &mut Context,
    operation: &'static str,
    work: F,
) -> Result<T, Fault>
where
    F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, T, Fault> + Send,
{
    boundaries.step_boundary(Boundary::new(operation, "store", Moment::BeforeChange));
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

impl CardApi for CardModule {
    type Store = DbStore;

    built!(reads list(List, ListRequest) -> ListResponse = list_cards);
    built!(reads get(Get, GetRequest) -> GetResponse = get_card);
    built!(reads get_masked(GetMasked, GetMaskedRequest) -> GetMaskedResponse = masked_card);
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
    built!(acts raise_dispute(RaiseDispute, RaiseDisputeRequest) -> RaiseDisputeResponse = raise);
    built!(acts add_dispute_evidence(AddDisputeEvidence, AddDisputeEvidenceRequest) -> AddDisputeEvidenceResponse = add_evidence_to);
    built!(acts withdraw_dispute(WithdrawDispute, WithdrawDisputeRequest) -> WithdrawDisputeResponse = withdraw);
    built!(acts prepare_top_up(PrepareTopUp, PrepareTopUpRequest) -> PrepareTopUpResponse = prepare_topup);
    built!(acts prepare_cash(PrepareCash, PrepareCashRequest) -> PrepareCashResponse = order_cash);
    built!(acts show_cash_code(ShowCashCode, ShowCashCodeRequest) -> ShowCashCodeResponse = cash_code);
    built!(reads list_cash_orders(ListCashOrders, ListCashOrdersRequest)
        -> ListCashOrdersResponse = cash_orders);
    built!(reads list_foreign_payments(ListForeignPayments, ListForeignPaymentsRequest)
        -> ListForeignPaymentsResponse = foreign_payments);
    built!(writes cancel_cash(CancelCash, CancelCashRequest) -> CancelCashResponse = cancel_cash_order);
    built!(writes handle_cash_request(HandleCashRequest, HandleCashRequestRequest)
        -> HandleCashRequestResponse = cash_question);
    built!(writes handle_cash_report(HandleCashReport, HandleCashReportRequest)
        -> HandleCashReportResponse = cash_report);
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
    built!(acts handle_dispute_change(HandleDisputeChange, HandleDisputeChangeRequest) -> HandleDisputeChangeResponse = dispute_change);
}
