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
    AcceptInvitationRequest, AcceptInvitationResponse, AnswerClaimRequest, AnswerClaimResponse,
    BuyPolicyRequest, BuyPolicyResponse, CancelEmergencyExitRequest, CancelEmergencyExitResponse,
    CancelGroupRequest, CancelGroupResponse, CancelPolicyRequest, CancelPolicyResponse,
    CastVoteRequest, CastVoteResponse, CloseDepositRequest, CloseDepositResponse, CloseGoalRequest,
    CloseGoalResponse, CreateGoalRequest, CreateGoalResponse, CreateGroupRequest,
    CreateGroupResponse, DecideGroupRequestRequest, DecideGroupRequestResponse, EndRuleRequest,
    EndRuleResponse, FileClaimRequest, FileClaimResponse, FreezeGroupRequest, FreezeGroupResponse,
    GetClaimRequest, GetClaimResponse, GetDepositRequest, GetDepositResponse, GetGoalRequest,
    GetGoalResponse, GetGroupRequest, GetGroupResponse, GetInterestStatementRequest,
    GetInterestStatementResponse, InviteMemberRequest, InviteMemberResponse, LeaveGroupRequest,
    LeaveGroupResponse, ListDepositTermsRequest, ListDepositTermsResponse, ListDepositsRequest,
    ListDepositsResponse, ListGoalsRequest, ListGoalsResponse, ListGroupEntriesRequest,
    ListGroupEntriesResponse, ListGroupsRequest, ListGroupsResponse, ListHoldingsRequest,
    ListHoldingsResponse, ListInsuranceProductsRequest, ListInsuranceProductsResponse,
    ListPoliciesRequest, ListPoliciesResponse, OpenDepositRequest, OpenDepositResponse,
    OpenVoteRequest, OpenVoteResponse, PrepareContributionRequest, PrepareContributionResponse,
    PrepareGroupContributionRequest, PrepareGroupContributionResponse, PrepareWithdrawalRequest,
    PrepareWithdrawalResponse, ProposeRulesRequest, ProposeRulesResponse, PutRuleRequest,
    PutRuleResponse, QuotePolicyRequest, QuotePolicyResponse, ReleaseDeceasedShareRequest,
    ReleaseDeceasedShareResponse, RequestEmergencyExitRequest, RequestEmergencyExitResponse,
    RequestGroupPayoutRequest, RequestGroupPayoutResponse, SavingsApi, SavingsError,
    SetAutoRenewRequest, SetAutoRenewResponse, SetMaturityChoiceRequest, SetMaturityChoiceResponse,
    SetNomineeRequest, SetNomineeResponse, UnfreezeGroupRequest, UnfreezeGroupResponse,
    UpdateGoalRequest, UpdateGoalResponse, VerifyCertificateRequest, VerifyCertificateResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct SavingsModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SavingsError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<SavingsError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<SavingsError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl SavingsApi for SavingsModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    acts create_goal(op::CreateGoal, CreateGoalRequest) -> CreateGoalResponse;
    writes update_goal(op::UpdateGoal, UpdateGoalRequest) -> UpdateGoalResponse;
    acts close_goal(op::CloseGoal, CloseGoalRequest) -> CloseGoalResponse;
    reads get_goal(op::GetGoal, GetGoalRequest) -> GetGoalResponse;
    reads list_goals(op::ListGoals, ListGoalsRequest) -> ListGoalsResponse;
    acts put_rule(op::PutRule, PutRuleRequest) -> PutRuleResponse;
    acts end_rule(op::EndRule, EndRuleRequest) -> EndRuleResponse;
    acts prepare_contribution(op::PrepareContribution, PrepareContributionRequest) -> PrepareContributionResponse;
    acts prepare_withdrawal(op::PrepareWithdrawal, PrepareWithdrawalRequest) -> PrepareWithdrawalResponse;
    writes request_emergency_exit(op::RequestEmergencyExit, RequestEmergencyExitRequest) -> RequestEmergencyExitResponse;
    writes cancel_emergency_exit(op::CancelEmergencyExit, CancelEmergencyExitRequest) -> CancelEmergencyExitResponse;
    reads get_interest_statement(op::GetInterestStatement, GetInterestStatementRequest) -> GetInterestStatementResponse;
    reads list_deposit_terms(op::ListDepositTerms, ListDepositTermsRequest) -> ListDepositTermsResponse;
    reads get_deposit(op::GetDeposit, GetDepositRequest) -> GetDepositResponse;
    reads list_deposits(op::ListDeposits, ListDepositsRequest) -> ListDepositsResponse;
    acts open_deposit(op::OpenDeposit, OpenDepositRequest) -> OpenDepositResponse;
    acts close_deposit(op::CloseDeposit, CloseDepositRequest) -> CloseDepositResponse;
    writes set_maturity_choice(op::SetMaturityChoice, SetMaturityChoiceRequest) -> SetMaturityChoiceResponse;
    reads verify_certificate(op::VerifyCertificate, VerifyCertificateRequest) -> VerifyCertificateResponse;
    acts create_group(op::CreateGroup, CreateGroupRequest) -> CreateGroupResponse;
    writes propose_rules(op::ProposeRules, ProposeRulesRequest) -> ProposeRulesResponse;
    writes invite_member(op::InviteMember, InviteMemberRequest) -> InviteMemberResponse;
    acts cancel_group(op::CancelGroup, CancelGroupRequest) -> CancelGroupResponse;
    writes leave_group(op::LeaveGroup, LeaveGroupRequest) -> LeaveGroupResponse;
    writes accept_invitation(op::AcceptInvitation, AcceptInvitationRequest) -> AcceptInvitationResponse;
    reads get_group(op::GetGroup, GetGroupRequest) -> GetGroupResponse;
    reads list_groups(op::ListGroups, ListGroupsRequest) -> ListGroupsResponse;
    reads list_group_entries(op::ListGroupEntries, ListGroupEntriesRequest) -> ListGroupEntriesResponse;
    acts prepare_group_contribution(op::PrepareGroupContribution, PrepareGroupContributionRequest) -> PrepareGroupContributionResponse;
    acts request_group_payout(op::RequestGroupPayout, RequestGroupPayoutRequest) -> RequestGroupPayoutResponse;
    acts decide_group_request(op::DecideGroupRequest, DecideGroupRequestRequest) -> DecideGroupRequestResponse;
    writes open_vote(op::OpenVote, OpenVoteRequest) -> OpenVoteResponse;
    writes cast_vote(op::CastVote, CastVoteRequest) -> CastVoteResponse;
    writes set_nominee(op::SetNominee, SetNomineeRequest) -> SetNomineeResponse;
    acts release_deceased_share(op::ReleaseDeceasedShare, ReleaseDeceasedShareRequest) -> ReleaseDeceasedShareResponse;
    writes freeze_group(op::FreezeGroup, FreezeGroupRequest) -> FreezeGroupResponse;
    writes unfreeze_group(op::UnfreezeGroup, UnfreezeGroupRequest) -> UnfreezeGroupResponse;
    reads list_insurance_products(op::ListInsuranceProducts, ListInsuranceProductsRequest) -> ListInsuranceProductsResponse;
    reads quote_policy(op::QuotePolicy, QuotePolicyRequest) -> QuotePolicyResponse;
    reads list_policies(op::ListPolicies, ListPoliciesRequest) -> ListPoliciesResponse;
    reads get_claim(op::GetClaim, GetClaimRequest) -> GetClaimResponse;
    acts buy_policy(op::BuyPolicy, BuyPolicyRequest) -> BuyPolicyResponse;
    acts cancel_policy(op::CancelPolicy, CancelPolicyRequest) -> CancelPolicyResponse;
    acts set_auto_renew(op::SetAutoRenew, SetAutoRenewRequest) -> SetAutoRenewResponse;
    acts file_claim(op::FileClaim, FileClaimRequest) -> FileClaimResponse;
    acts answer_claim(op::AnswerClaim, AnswerClaimRequest) -> AnswerClaimResponse;
    reads list_holdings(op::ListHoldings, ListHoldingsRequest) -> ListHoldingsResponse;
}
