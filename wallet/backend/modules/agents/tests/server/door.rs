// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls the module by the names of its operations, as the request layer does.

use agents::{AgentApi, AgentError, OPERATIONS, op};
use kit_contract::{Body, Call, Door, Halted, Operation, Refusal, enter, leave};
use kit_db::{Cause, DbError};
use kit_errors::GeneralError;

use crate::world::World;

macro_rules! acts {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let done = $world
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&done?))
    }};
}

enum Stop {
    Refused(Refusal<AgentError>),
    Database,
}

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

/// The change stands in the transaction of the caller, which a refusal takes back.
macro_rules! writes {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let module = &$world.module;
        let mut context = $world.context();
        let cause = Cause::operation(concat!("agent.", stringify!($op)));
        let outcome = context
            .transaction_boxed(cause, |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let done = module.$method(tx, admitted, request).await;
                    done.map_err(Stop::Refused)
                })
            })
            .await;
        match outcome {
            Ok(answer) => Ok(leave(&answer)),
            Err(Stop::Refused(refusal)) => Err(refusal.into()),
            Err(Stop::Database) => {
                Err(Refusal::<AgentError>::from(GeneralError::StoppedForSafety).into())
            }
        }
    }};
}

impl Door for World {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        match name {
            "Apply" => acts!(self, call, request, Apply, apply),
            "GetAgent" => acts!(self, call, request, GetAgent, get_agent),
            "DecideApplication" => {
                acts!(self, call, request, DecideApplication, decide_application)
            }
            "ApproveContract" => acts!(self, call, request, ApproveContract, approve_contract),
            "AcceptContract" => acts!(self, call, request, AcceptContract, accept_contract),
            "GetTraining" => acts!(self, call, request, GetTraining, get_training),
            "SubmitTest" => acts!(self, call, request, SubmitTest, submit_test),
            "AddOutlet" => acts!(self, call, request, AddOutlet, add_outlet),
            "UpdateOutlet" => acts!(self, call, request, UpdateOutlet, update_outlet),
            "RequestOutletMove" => {
                acts!(self, call, request, RequestOutletMove, request_outlet_move)
            }
            "DecideOutletMove" => acts!(self, call, request, DecideOutletMove, decide_outlet_move),
            "RecordVisit" => acts!(self, call, request, RecordVisit, record_visit),
            "BindDevice" => acts!(self, call, request, BindDevice, bind_device),
            "ReplaceOutletCode" => {
                acts!(self, call, request, ReplaceOutletCode, replace_outlet_code)
            }
            "SetOutletStatus" => acts!(self, call, request, SetOutletStatus, set_outlet_status),
            "SetAgentStatus" => acts!(self, call, request, SetAgentStatus, set_agent_status),
            "Terminate" => acts!(self, call, request, Terminate, terminate),
            "AddAssistant" => acts!(self, call, request, AddAssistant, add_assistant),
            "UpdateAssistant" => acts!(self, call, request, UpdateAssistant, update_assistant),
            "RemoveAssistant" => acts!(self, call, request, RemoveAssistant, remove_assistant),
            "OpenShift" => acts!(self, call, request, OpenShift, open_shift),
            "CloseShift" => acts!(self, call, request, CloseShift, close_shift),
            "RecordCashEntry" => acts!(self, call, request, RecordCashEntry, record_cash_entry),
            "CloseDay" => acts!(self, call, request, CloseDay, close_day),
            "GetCashBook" => acts!(self, call, request, GetCashBook, get_cash_book),
            "PrepareCashIn" => acts!(self, call, request, PrepareCashIn, prepare_cash_in),
            "PrepareCashOut" => acts!(self, call, request, PrepareCashOut, prepare_cash_out),
            "ConfirmHandover" => acts!(self, call, request, ConfirmHandover, confirm_handover),
            "ReportNoCash" => acts!(self, call, request, ReportNoCash, report_no_cash),
            "SetStrangerDeposits" => writes!(
                self,
                call,
                request,
                SetStrangerDeposits,
                set_stranger_deposits
            ),
            "PrepareFloatTransfer" => acts!(
                self,
                call,
                request,
                PrepareFloatTransfer,
                prepare_float_transfer
            ),
            "PrepareFloatWithdrawal" => acts!(
                self,
                call,
                request,
                PrepareFloatWithdrawal,
                prepare_float_withdrawal
            ),
            "GetFloat" => acts!(self, call, request, GetFloat, get_float),
            "GetCommission" => acts!(self, call, request, GetCommission, get_commission),
            "GetStatement" => acts!(self, call, request, GetStatement, get_statement),
            "ListAgents" => acts!(self, call, request, ListAgents, list_agents),
            "ListOutlets" => acts!(self, call, request, ListOutlets, list_outlets),
            "ListVisits" => acts!(self, call, request, ListVisits, list_visits),
            "GetHandOver" => acts!(self, call, request, GetHandOver, get_hand_over),
            "DecideHandOver" => acts!(self, call, request, DecideHandOver, decide_hand_over),
            "RequestFloat" => acts!(self, call, request, RequestFloat, request_float),
            "AcceptRequest" => acts!(self, call, request, AcceptRequest, accept_request),
            "UpdateRequest" => acts!(self, call, request, UpdateRequest, update_request),
            "ConfirmCash" => acts!(self, call, request, ConfirmCash, confirm_cash),
            "CancelRequest" => acts!(self, call, request, CancelRequest, cancel_request),
            "PrintBalance" => acts!(self, call, request, PrintBalance, print_balance),
            "RecordCardHandout" => {
                acts!(self, call, request, RecordCardHandout, record_card_handout)
            }
            "FindOutlets" => acts!(self, call, request, FindOutlets, find_outlets),
            "CheckOutlet" => acts!(self, call, request, CheckOutlet, check_outlet),
            "ReportOutlet" => writes!(self, call, request, ReportOutlet, report_outlet),
            "EndPayoutAccount" => acts!(self, call, request, EndPayoutAccount, end_payout_account),
            "ServeFromFloat" => acts!(self, call, request, ServeFromFloat, serve_from_float),
            _ => Err(Refusal::<AgentError>::from(GeneralError::NotFound).into()),
        }
    }
}
