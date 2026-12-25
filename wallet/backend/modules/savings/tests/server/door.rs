// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls the module by the names of its operations, as the request layer does.

use kit_contract::{Body, Call, Door, Halted, Operation, Refusal, enter, leave};
use kit_db::{Cause, DbError};
use kit_errors::GeneralError;
use savings::{OPERATIONS, SavingsApi, SavingsError, op};

use crate::world::World;

macro_rules! reads {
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

macro_rules! acts {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {
        reads!($world, $call, $request, $op, $method)
    };
}

enum Stop {
    Refused(Refusal<SavingsError>),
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
        let cause = Cause::operation(concat!("savings.", stringify!($op)));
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
                Err(Refusal::<SavingsError>::from(GeneralError::StoppedForSafety).into())
            }
        }
    }};
}

impl Door for World {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    #[expect(clippy::too_many_lines, reason = "one line for each operation")]
    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        match name {
            "CreateGoal" => acts!(self, call, request, CreateGoal, create_goal),
            "UpdateGoal" => writes!(self, call, request, UpdateGoal, update_goal),
            "CloseGoal" => acts!(self, call, request, CloseGoal, close_goal),
            "GetGoal" => reads!(self, call, request, GetGoal, get_goal),
            "ListGoals" => reads!(self, call, request, ListGoals, list_goals),
            "PutRule" => acts!(self, call, request, PutRule, put_rule),
            "EndRule" => acts!(self, call, request, EndRule, end_rule),
            "PrepareContribution" => acts!(
                self,
                call,
                request,
                PrepareContribution,
                prepare_contribution
            ),
            "PrepareWithdrawal" => {
                acts!(self, call, request, PrepareWithdrawal, prepare_withdrawal)
            }
            "RequestEmergencyExit" => writes!(
                self,
                call,
                request,
                RequestEmergencyExit,
                request_emergency_exit
            ),
            "CancelEmergencyExit" => writes!(
                self,
                call,
                request,
                CancelEmergencyExit,
                cancel_emergency_exit
            ),
            "GetInterestStatement" => reads!(
                self,
                call,
                request,
                GetInterestStatement,
                get_interest_statement
            ),
            "ListDepositTerms" => reads!(self, call, request, ListDepositTerms, list_deposit_terms),
            "GetDeposit" => reads!(self, call, request, GetDeposit, get_deposit),
            "ListDeposits" => reads!(self, call, request, ListDeposits, list_deposits),
            "OpenDeposit" => acts!(self, call, request, OpenDeposit, open_deposit),
            "CloseDeposit" => acts!(self, call, request, CloseDeposit, close_deposit),
            "SetMaturityChoice" => {
                writes!(self, call, request, SetMaturityChoice, set_maturity_choice)
            }
            "VerifyCertificate" => {
                reads!(self, call, request, VerifyCertificate, verify_certificate)
            }
            "CreateGroup" => acts!(self, call, request, CreateGroup, create_group),
            "ProposeRules" => writes!(self, call, request, ProposeRules, propose_rules),
            "InviteMember" => writes!(self, call, request, InviteMember, invite_member),
            "CancelGroup" => acts!(self, call, request, CancelGroup, cancel_group),
            "LeaveGroup" => writes!(self, call, request, LeaveGroup, leave_group),
            "AcceptInvitation" => writes!(self, call, request, AcceptInvitation, accept_invitation),
            "GetGroup" => reads!(self, call, request, GetGroup, get_group),
            "ListGroups" => reads!(self, call, request, ListGroups, list_groups),
            "ListGroupEntries" => reads!(self, call, request, ListGroupEntries, list_group_entries),
            "PrepareGroupContribution" => acts!(
                self,
                call,
                request,
                PrepareGroupContribution,
                prepare_group_contribution
            ),
            "RequestGroupPayout" => acts!(
                self,
                call,
                request,
                RequestGroupPayout,
                request_group_payout
            ),
            "DecideGroupRequest" => acts!(
                self,
                call,
                request,
                DecideGroupRequest,
                decide_group_request
            ),
            "OpenVote" => writes!(self, call, request, OpenVote, open_vote),
            "CastVote" => writes!(self, call, request, CastVote, cast_vote),
            "SetNominee" => writes!(self, call, request, SetNominee, set_nominee),
            "ReleaseDeceasedShare" => acts!(
                self,
                call,
                request,
                ReleaseDeceasedShare,
                release_deceased_share
            ),
            "FreezeGroup" => writes!(self, call, request, FreezeGroup, freeze_group),
            "UnfreezeGroup" => writes!(self, call, request, UnfreezeGroup, unfreeze_group),
            "ListInsuranceProducts" => reads!(
                self,
                call,
                request,
                ListInsuranceProducts,
                list_insurance_products
            ),
            "QuotePolicy" => reads!(self, call, request, QuotePolicy, quote_policy),
            "ListPolicies" => reads!(self, call, request, ListPolicies, list_policies),
            "GetClaim" => reads!(self, call, request, GetClaim, get_claim),
            "BuyPolicy" => acts!(self, call, request, BuyPolicy, buy_policy),
            "CancelPolicy" => acts!(self, call, request, CancelPolicy, cancel_policy),
            "SetAutoRenew" => acts!(self, call, request, SetAutoRenew, set_auto_renew),
            "FileClaim" => acts!(self, call, request, FileClaim, file_claim),
            "AnswerClaim" => acts!(self, call, request, AnswerClaim, answer_claim),
            "ListHoldings" => reads!(self, call, request, ListHoldings, list_holdings),
            _ => Err(Refusal::<SavingsError>::from(GeneralError::NotFound).into()),
        }
    }
}
