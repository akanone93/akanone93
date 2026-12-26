// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`.

use core::future::{Future, ready};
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
    (built_reads $method:ident($op:ty, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            context: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<AgentError>> {
            let done = self.$work(context, admitted, request).await;
            done.map_err(|fault| Refusal::from(fault))
        }
    };
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, Refusal<AgentError>>> + Send {
            ready(Err(Refusal::from(GeneralError::FeatureDisabled).into()))
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, Refusal<AgentError>>> + Send {
            ready(Err(Refusal::from(GeneralError::FeatureDisabled).into()))
        }
    };
    (built_writes $method:ident($op:ty, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<AgentError>> {
            let done = self.$work(tx, admitted, request).await;
            done.map_err(|fault| Refusal::from(fault))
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
        fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, Halt<AgentError>>> + Send {
            ready(Err(Refusal::from(GeneralError::FeatureDisabled).into()))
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
    built_acts apply(op::Apply, ApplyRequest) -> ApplyResponse = apply_for;
    built_reads get_agent(op::GetAgent, GetAgentRequest) -> GetAgentResponse = get_record;
    built_acts decide_application(op::DecideApplication, DecideApplicationRequest) -> DecideApplicationResponse = decide;
    built_acts approve_contract(op::ApproveContract, ApproveContractRequest) -> ApproveContractResponse = approve_contract_of;
    built_acts accept_contract(op::AcceptContract, AcceptContractRequest) -> AcceptContractResponse = accept_contract_of;
    built_reads get_training(op::GetTraining, GetTrainingRequest) -> GetTrainingResponse = training;
    built_acts submit_test(op::SubmitTest, SubmitTestRequest) -> SubmitTestResponse = test_attempt;
    built_acts add_outlet(op::AddOutlet, AddOutletRequest) -> AddOutletResponse = add_outlet_of;
    built_acts update_outlet(op::UpdateOutlet, UpdateOutletRequest) -> UpdateOutletResponse = update_outlet_of;
    built_acts request_outlet_move(op::RequestOutletMove, RequestOutletMoveRequest) -> RequestOutletMoveResponse = request_move;
    built_acts decide_outlet_move(op::DecideOutletMove, DecideOutletMoveRequest) -> DecideOutletMoveResponse = decide_move;
    built_acts record_visit(op::RecordVisit, RecordVisitRequest) -> RecordVisitResponse = visit;
    built_acts bind_device(op::BindDevice, BindDeviceRequest) -> BindDeviceResponse = bind;
    built_acts replace_outlet_code(op::ReplaceOutletCode, ReplaceOutletCodeRequest) -> ReplaceOutletCodeResponse = replace_code;
    built_acts set_outlet_status(op::SetOutletStatus, SetOutletStatusRequest) -> SetOutletStatusResponse = outlet_status;
    built_acts set_agent_status(op::SetAgentStatus, SetAgentStatusRequest) -> SetAgentStatusResponse = agent_status;
    acts terminate(op::Terminate, TerminateRequest) -> TerminateResponse;
    built_acts add_assistant(op::AddAssistant, AddAssistantRequest) -> AddAssistantResponse = add_assistant_of;
    built_acts update_assistant(op::UpdateAssistant, UpdateAssistantRequest) -> UpdateAssistantResponse = change_assistant;
    built_acts remove_assistant(op::RemoveAssistant, RemoveAssistantRequest) -> RemoveAssistantResponse = end_assistant;
    built_acts open_shift(op::OpenShift, OpenShiftRequest) -> OpenShiftResponse = open_shift_of;
    built_acts close_shift(op::CloseShift, CloseShiftRequest) -> CloseShiftResponse = close_shift_of;
    built_acts record_cash_entry(op::RecordCashEntry, RecordCashEntryRequest) -> RecordCashEntryResponse = record_entry_of;
    built_acts close_day(op::CloseDay, CloseDayRequest) -> CloseDayResponse = close_day_of;
    built_reads get_cash_book(op::GetCashBook, GetCashBookRequest) -> GetCashBookResponse = cash_book_of;
    built_acts prepare_cash_in(op::PrepareCashIn, PrepareCashInRequest) -> PrepareCashInResponse = cash_in;
    built_acts prepare_cash_out(op::PrepareCashOut, PrepareCashOutRequest) -> PrepareCashOutResponse = cash_out;
    built_acts confirm_handover(op::ConfirmHandover, ConfirmHandoverRequest) -> ConfirmHandoverResponse = confirm_handover_of;
    built_acts report_no_cash(op::ReportNoCash, ReportNoCashRequest) -> ReportNoCashResponse = report_no_cash_of;
    built_writes set_stranger_deposits(op::SetStrangerDeposits, SetStrangerDepositsRequest) -> SetStrangerDepositsResponse = stranger_deposits;
    built_acts prepare_float_transfer(op::PrepareFloatTransfer, PrepareFloatTransferRequest) -> PrepareFloatTransferResponse = float_transfer;
    built_acts prepare_float_withdrawal(op::PrepareFloatWithdrawal, PrepareFloatWithdrawalRequest) -> PrepareFloatWithdrawalResponse = float_withdrawal;
    built_reads get_float(op::GetFloat, GetFloatRequest) -> GetFloatResponse = float_of;
    built_reads get_commission(op::GetCommission, GetCommissionRequest) -> GetCommissionResponse = commission_of;
    built_reads get_statement(op::GetStatement, GetStatementRequest) -> GetStatementResponse = statement_of;
    reads list_agents(op::ListAgents, ListAgentsRequest) -> ListAgentsResponse;
    reads list_outlets(op::ListOutlets, ListOutletsRequest) -> ListOutletsResponse;
    reads list_visits(op::ListVisits, ListVisitsRequest) -> ListVisitsResponse;
    built_reads get_hand_over(op::GetHandOver, GetHandOverRequest) -> GetHandOverResponse = hand_over_of;
    built_acts decide_hand_over(op::DecideHandOver, DecideHandOverRequest) -> DecideHandOverResponse = decide_hand_over_of;
    built_acts request_float(op::RequestFloat, RequestFloatRequest) -> RequestFloatResponse = request_float_of;
    built_acts accept_request(op::AcceptRequest, AcceptRequestRequest) -> AcceptRequestResponse = accept_request_of;
    built_acts update_request(op::UpdateRequest, UpdateRequestRequest) -> UpdateRequestResponse = update_request_of;
    built_acts confirm_cash(op::ConfirmCash, ConfirmCashRequest) -> ConfirmCashResponse = confirm_cash_of;
    built_acts cancel_request(op::CancelRequest, CancelRequestRequest) -> CancelRequestResponse = cancel_request_of;
    built_acts print_balance(op::PrintBalance, PrintBalanceRequest) -> PrintBalanceResponse = print_balance_of;
    built_acts record_card_handout(op::RecordCardHandout, RecordCardHandoutRequest) -> RecordCardHandoutResponse = card_handout_of;
    reads find_outlets(op::FindOutlets, FindOutletsRequest) -> FindOutletsResponse;
    reads check_outlet(op::CheckOutlet, CheckOutletRequest) -> CheckOutletResponse;
    writes report_outlet(op::ReportOutlet, ReportOutletRequest) -> ReportOutletResponse;
    built_acts end_payout_account(op::EndPayoutAccount, EndPayoutAccountRequest) -> EndPayoutAccountResponse = end_payout;
}
