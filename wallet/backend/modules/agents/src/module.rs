// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};

use crate::{
    AcceptContractRequest, AcceptContractResponse, AcceptRequestRequest, AcceptRequestResponse,
    AddAssistantRequest, AddAssistantResponse, AddOutletRequest, AddOutletResponse, AgentApi,
    AgentError, ApplyRequest, ApplyResponse, ApproveContractRequest, ApproveContractResponse,
    BindDeviceRequest, BindDeviceResponse, CancelRequestRequest, CancelRequestResponse,
    CheckOutletRequest, CheckOutletResponse, CloseDayRequest, CloseDayResponse, CloseShiftRequest,
    CloseShiftResponse, ConfirmCashRequest, ConfirmCashResponse, ConfirmHandoverRequest,
    ConfirmHandoverResponse, DecideApplicationRequest, DecideApplicationResponse,
    DecideHandOverRequest, DecideHandOverResponse, DecideOutletMoveRequest,
    DecideOutletMoveResponse, EndPayoutAccountRequest, EndPayoutAccountResponse,
    FindOutletsRequest, FindOutletsResponse, GetAgentRequest, GetAgentResponse, GetCashBookRequest,
    GetCashBookResponse, GetCommissionRequest, GetCommissionResponse, GetFloatRequest,
    GetFloatResponse, GetHandOverRequest, GetHandOverResponse, GetStatementRequest,
    GetStatementResponse, GetTrainingRequest, GetTrainingResponse, ListAgentsRequest,
    ListAgentsResponse, ListOutletsRequest, ListOutletsResponse, ListVisitsRequest,
    ListVisitsResponse, OpenShiftRequest, OpenShiftResponse, Outside, PrepareCashInRequest,
    PrepareCashInResponse, PrepareCashOutRequest, PrepareCashOutResponse,
    PrepareFloatTransferRequest, PrepareFloatTransferResponse, PrepareFloatWithdrawalRequest,
    PrepareFloatWithdrawalResponse, PrintBalanceRequest, PrintBalanceResponse,
    RecordCardHandoutRequest, RecordCardHandoutResponse, RecordCashEntryRequest,
    RecordCashEntryResponse, RecordVisitRequest, RecordVisitResponse, RemoveAssistantRequest,
    RemoveAssistantResponse, ReplaceOutletCodeRequest, ReplaceOutletCodeResponse,
    ReportNoCashRequest, ReportNoCashResponse, ReportOutletRequest, ReportOutletResponse,
    RequestFloatRequest, RequestFloatResponse, RequestOutletMoveRequest, RequestOutletMoveResponse,
    SetAgentStatusRequest, SetAgentStatusResponse, SetOutletStatusRequest, SetOutletStatusResponse,
    SetStrangerDepositsRequest, SetStrangerDepositsResponse, SubmitTestRequest, SubmitTestResponse,
    TerminateRequest, TerminateResponse, UpdateAssistantRequest, UpdateAssistantResponse,
    UpdateOutletRequest, UpdateOutletResponse, UpdateRequestRequest, UpdateRequestResponse, op,
};

/// The module over its database and what it needs from others.
pub struct AgentModule<O> {
    pub(crate) outside: O,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) boundaries: Boundaries,
}

impl<O: Outside> AgentModule<O> {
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
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<AgentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<AgentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (built_acts $method:ident($op:ty, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            context: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Halt<AgentError>> {
            let done = self.$work(context, admitted, request).await;
            done.map_err(|fault| Halt::from(Refusal::from(fault)))
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<AgentError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($kind:ident $method:ident($op:ty, $request:ty) -> $answer:ty $(= $work:ident)?;)+) => {
        impl<O: Outside> AgentApi for AgentModule<O> {
            type Store = DbStore;

            $(operation!($kind $method($op, $request) -> $answer $(= $work)?);)+
        }
    };
}

operations! {
    acts apply(op::Apply, ApplyRequest) -> ApplyResponse;
    reads get_agent(op::GetAgent, GetAgentRequest) -> GetAgentResponse;
    acts decide_application(op::DecideApplication, DecideApplicationRequest) -> DecideApplicationResponse;
    acts approve_contract(op::ApproveContract, ApproveContractRequest) -> ApproveContractResponse;
    acts accept_contract(op::AcceptContract, AcceptContractRequest) -> AcceptContractResponse;
    reads get_training(op::GetTraining, GetTrainingRequest) -> GetTrainingResponse;
    acts submit_test(op::SubmitTest, SubmitTestRequest) -> SubmitTestResponse;
    acts add_outlet(op::AddOutlet, AddOutletRequest) -> AddOutletResponse;
    acts update_outlet(op::UpdateOutlet, UpdateOutletRequest) -> UpdateOutletResponse;
    acts request_outlet_move(op::RequestOutletMove, RequestOutletMoveRequest) -> RequestOutletMoveResponse;
    acts decide_outlet_move(op::DecideOutletMove, DecideOutletMoveRequest) -> DecideOutletMoveResponse;
    acts record_visit(op::RecordVisit, RecordVisitRequest) -> RecordVisitResponse;
    acts bind_device(op::BindDevice, BindDeviceRequest) -> BindDeviceResponse;
    acts replace_outlet_code(op::ReplaceOutletCode, ReplaceOutletCodeRequest) -> ReplaceOutletCodeResponse;
    acts set_outlet_status(op::SetOutletStatus, SetOutletStatusRequest) -> SetOutletStatusResponse;
    acts set_agent_status(op::SetAgentStatus, SetAgentStatusRequest) -> SetAgentStatusResponse;
    acts terminate(op::Terminate, TerminateRequest) -> TerminateResponse;
    acts add_assistant(op::AddAssistant, AddAssistantRequest) -> AddAssistantResponse;
    acts update_assistant(op::UpdateAssistant, UpdateAssistantRequest) -> UpdateAssistantResponse;
    acts remove_assistant(op::RemoveAssistant, RemoveAssistantRequest) -> RemoveAssistantResponse;
    acts open_shift(op::OpenShift, OpenShiftRequest) -> OpenShiftResponse;
    acts close_shift(op::CloseShift, CloseShiftRequest) -> CloseShiftResponse;
    acts record_cash_entry(op::RecordCashEntry, RecordCashEntryRequest) -> RecordCashEntryResponse;
    acts close_day(op::CloseDay, CloseDayRequest) -> CloseDayResponse;
    reads get_cash_book(op::GetCashBook, GetCashBookRequest) -> GetCashBookResponse;
    acts prepare_cash_in(op::PrepareCashIn, PrepareCashInRequest) -> PrepareCashInResponse;
    acts prepare_cash_out(op::PrepareCashOut, PrepareCashOutRequest) -> PrepareCashOutResponse;
    acts confirm_handover(op::ConfirmHandover, ConfirmHandoverRequest) -> ConfirmHandoverResponse;
    acts report_no_cash(op::ReportNoCash, ReportNoCashRequest) -> ReportNoCashResponse;
    writes set_stranger_deposits(op::SetStrangerDeposits, SetStrangerDepositsRequest) -> SetStrangerDepositsResponse;
    acts prepare_float_transfer(op::PrepareFloatTransfer, PrepareFloatTransferRequest) -> PrepareFloatTransferResponse;
    acts prepare_float_withdrawal(op::PrepareFloatWithdrawal, PrepareFloatWithdrawalRequest) -> PrepareFloatWithdrawalResponse;
    reads get_float(op::GetFloat, GetFloatRequest) -> GetFloatResponse;
    reads get_commission(op::GetCommission, GetCommissionRequest) -> GetCommissionResponse;
    reads get_statement(op::GetStatement, GetStatementRequest) -> GetStatementResponse;
    reads list_agents(op::ListAgents, ListAgentsRequest) -> ListAgentsResponse;
    reads list_outlets(op::ListOutlets, ListOutletsRequest) -> ListOutletsResponse;
    reads list_visits(op::ListVisits, ListVisitsRequest) -> ListVisitsResponse;
    reads get_hand_over(op::GetHandOver, GetHandOverRequest) -> GetHandOverResponse;
    acts decide_hand_over(op::DecideHandOver, DecideHandOverRequest) -> DecideHandOverResponse;
    acts request_float(op::RequestFloat, RequestFloatRequest) -> RequestFloatResponse;
    acts accept_request(op::AcceptRequest, AcceptRequestRequest) -> AcceptRequestResponse;
    acts update_request(op::UpdateRequest, UpdateRequestRequest) -> UpdateRequestResponse;
    acts confirm_cash(op::ConfirmCash, ConfirmCashRequest) -> ConfirmCashResponse;
    acts cancel_request(op::CancelRequest, CancelRequestRequest) -> CancelRequestResponse;
    acts print_balance(op::PrintBalance, PrintBalanceRequest) -> PrintBalanceResponse;
    acts record_card_handout(op::RecordCardHandout, RecordCardHandoutRequest) -> RecordCardHandoutResponse;
    reads find_outlets(op::FindOutlets, FindOutletsRequest) -> FindOutletsResponse;
    reads check_outlet(op::CheckOutlet, CheckOutletRequest) -> CheckOutletResponse;
    writes report_outlet(op::ReportOutlet, ReportOutletRequest) -> ReportOutletResponse;
    built_acts end_payout_account(op::EndPayoutAccount, EndPayoutAccountRequest) -> EndPayoutAccountResponse = end_payout;
}
