// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations.

use std::sync::Arc;

use kit_contract::{Admitted, Caller, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_flow::Boundaries;
use kit_ids::{Clock, PartyId, Random};

use crate::common::{Once, person};
use crate::fault::{Fault, NOT_FOUND, halt, refusal};
use crate::goal_money::{Wanted, asker, contribution, withdrawal};
use crate::ports::Outside;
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
pub struct SavingsModule<O> {
    pub(crate) outside: O,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) boundaries: Boundaries,
}

impl<O: Outside> SavingsModule<O> {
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

/// The person whose own objects a read shows; none for staff, whose permission the request
/// layer has checked.
fn reader<T: kit_contract::Declared>(admitted: &Admitted<T>) -> Result<Option<PartyId>, Fault> {
    if admitted.principal().caller() == Caller::Staff {
        return Ok(None);
    }
    person(admitted).map(Some)
}

/// Whose objects a list shows: of staff the named party, of a person only their own.
fn listed<T: kit_contract::Declared>(
    admitted: &Admitted<T>,
    named: Option<PartyId>,
) -> Result<PartyId, Fault> {
    match (reader(admitted)?, named) {
        (None, Some(party)) => Ok(party),
        (Some(own), None) => Ok(own),
        (Some(own), Some(party)) if own == party => Ok(own),
        _ => Err(NOT_FOUND),
    }
}

/// An operation whose work is a function of another file.
macro_rules! flow {
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty = $flow:ident) => {
        async fn $method(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<SavingsError>> {
            self.$flow(tx, admitted, request).await.map_err(refusal)
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty = $flow:ident) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Halt<SavingsError>> {
            self.$flow(ctx, admitted, request).await.map_err(halt)
        }
    };
}

impl<O: Outside> SavingsApi for SavingsModule<O> {
    type Store = DbStore;

    async fn create_goal(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateGoal>,
        request: CreateGoalRequest,
    ) -> Result<CreateGoalResponse, Halt<SavingsError>> {
        self.create_goal_flow(ctx, admitted, request)
            .await
            .map_err(halt)
    }
    async fn update_goal(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UpdateGoal>,
        request: UpdateGoalRequest,
    ) -> Result<UpdateGoalResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        self.update_goal_flow(ctx, &once, party, request)
            .await
            .map_err(halt)
    }
    async fn close_goal(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CloseGoal>,
        request: CloseGoalRequest,
    ) -> Result<CloseGoalResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        let closed = self
            .close_goal_flow(ctx, Some(&once), party, request.goal_id)
            .await;
        Ok(CloseGoalResponse {
            goal: closed.map_err(halt)?,
        })
    }
    async fn get_goal(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetGoal>,
        request: GetGoalRequest,
    ) -> Result<GetGoalResponse, Refusal<SavingsError>> {
        let party = reader(admitted).map_err(refusal)?;
        let goal = self.get_goal_flow(ctx, party, request.goal_id).await;
        let goal = goal.map_err(refusal)?;
        let rules = self.rules_of(ctx, goal.id).await.map_err(refusal)?;
        Ok(GetGoalResponse { goal, rules })
    }
    async fn list_goals(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListGoals>,
        request: ListGoalsRequest,
    ) -> Result<ListGoalsResponse, Refusal<SavingsError>> {
        let party = listed(admitted, request.party_id).map_err(refusal)?;
        self.list_goals_flow(ctx, party, request)
            .await
            .map_err(refusal)
    }
    async fn prepare_contribution(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareContribution>,
        request: PrepareContributionRequest,
    ) -> Result<PrepareContributionResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        let wanted = Wanted {
            goal: request.goal_id,
            wallet: request.source_wallet_id,
            amount: request.amount,
            out: false,
        };
        let quote = self.quote_flow(ctx, &once, party, wanted).await;
        let answer = contribution(quote.map_err(halt)?);
        self.kept(ctx, &once, answer).await.map_err(halt)
    }
    async fn prepare_withdrawal(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareWithdrawal>,
        request: PrepareWithdrawalRequest,
    ) -> Result<PrepareWithdrawalResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        let wanted = Wanted {
            goal: request.goal_id,
            wallet: request.destination_wallet_id,
            amount: request.amount,
            out: true,
        };
        let quote = self.quote_flow(ctx, &once, party, wanted).await;
        let answer = withdrawal(quote.map_err(halt)?);
        self.kept(ctx, &once, answer).await.map_err(halt)
    }
    async fn request_emergency_exit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestEmergencyExit>,
        request: RequestEmergencyExitRequest,
    ) -> Result<RequestEmergencyExitResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        let goal = self
            .request_exit_flow(ctx, &once, party, request.goal_id)
            .await;
        Ok(RequestEmergencyExitResponse {
            goal: goal.map_err(halt)?,
        })
    }
    async fn cancel_emergency_exit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelEmergencyExit>,
        request: CancelEmergencyExitRequest,
    ) -> Result<CancelEmergencyExitResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        let goal = self
            .cancel_exit_flow(ctx, &once, party, request.goal_id)
            .await;
        Ok(CancelEmergencyExitResponse {
            goal: goal.map_err(halt)?,
        })
    }

    async fn put_rule(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutRule>,
        request: PutRuleRequest,
    ) -> Result<PutRuleResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        self.put_rule_flow(ctx, admitted, &once, party, request)
            .await
            .map_err(halt)
    }
    async fn end_rule(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndRule>,
        request: EndRuleRequest,
    ) -> Result<EndRuleResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        self.end_rule_flow(ctx, admitted, &once, party, request)
            .await
            .map_err(halt)
    }
    async fn get_interest_statement(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetInterestStatement>,
        request: GetInterestStatementRequest,
    ) -> Result<GetInterestStatementResponse, Refusal<SavingsError>> {
        let party = reader(admitted).map_err(refusal)?;
        self.statement_flow(ctx, party, request)
            .await
            .map_err(refusal)
    }
    #[expect(clippy::unused_async_trait_impl, reason = "the terms are settings")]
    async fn list_deposit_terms(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDepositTerms>,
        request: ListDepositTermsRequest,
    ) -> Result<ListDepositTermsResponse, Refusal<SavingsError>> {
        let _ = (ctx, admitted);
        self.list_terms_flow(&request).map_err(refusal)
    }
    async fn get_deposit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetDeposit>,
        request: GetDepositRequest,
    ) -> Result<GetDepositResponse, Refusal<SavingsError>> {
        let party = reader(admitted).map_err(refusal)?;
        self.get_deposit_flow(ctx, party, request.deposit_id, request.closing_amount)
            .await
            .map_err(refusal)
    }
    async fn list_deposits(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDeposits>,
        request: ListDepositsRequest,
    ) -> Result<ListDepositsResponse, Refusal<SavingsError>> {
        let party = listed(admitted, request.party_id).map_err(refusal)?;
        self.list_deposits_flow(ctx, party, request)
            .await
            .map_err(refusal)
    }
    async fn open_deposit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::OpenDeposit>,
        request: OpenDepositRequest,
    ) -> Result<OpenDepositResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        self.open_deposit_flow(ctx, &once, party, request)
            .await
            .map_err(halt)
    }
    async fn close_deposit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CloseDeposit>,
        request: CloseDepositRequest,
    ) -> Result<CloseDepositResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        self.close_deposit_flow(ctx, &once, party, request)
            .await
            .map_err(halt)
    }
    async fn set_maturity_choice(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetMaturityChoice>,
        request: SetMaturityChoiceRequest,
    ) -> Result<SetMaturityChoiceResponse, Refusal<SavingsError>> {
        let work = async {
            let once = Once::of(admitted, &request)?;
            if let Some(first) = once.first(tx).await? {
                return Ok(first);
            }
            let party = person(admitted)?;
            let answer = self.set_choice_flow(tx, party, &request).await?;
            once.keep(tx, &answer).await?;
            Ok::<_, Fault>(answer)
        };
        work.await.map_err(refusal)
    }
    async fn verify_certificate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::VerifyCertificate>,
        request: VerifyCertificateRequest,
    ) -> Result<VerifyCertificateResponse, Refusal<SavingsError>> {
        let _ = admitted;
        let code = request.code.as_str().to_owned();
        self.verify_flow(ctx, code).await.map_err(refusal)
    }
    flow!(acts create_group(op::CreateGroup, CreateGroupRequest) -> CreateGroupResponse = create_group_flow);
    flow!(writes propose_rules(op::ProposeRules, ProposeRulesRequest) -> ProposeRulesResponse = propose_rules_flow);
    flow!(writes invite_member(op::InviteMember, InviteMemberRequest) -> InviteMemberResponse = invite_member_flow);
    flow!(acts cancel_group(op::CancelGroup, CancelGroupRequest) -> CancelGroupResponse = cancel_group_flow);
    flow!(writes leave_group(op::LeaveGroup, LeaveGroupRequest) -> LeaveGroupResponse = leave_group_flow);
    flow!(writes accept_invitation(op::AcceptInvitation, AcceptInvitationRequest) -> AcceptInvitationResponse = accept_invitation_flow);
    async fn get_group(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetGroup>,
        request: GetGroupRequest,
    ) -> Result<GetGroupResponse, Refusal<SavingsError>> {
        let party = reader(admitted).map_err(refusal)?;
        let done = self.get_group_flow(ctx, party, request).await;
        done.map_err(refusal)
    }
    async fn list_groups(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListGroups>,
        request: ListGroupsRequest,
    ) -> Result<ListGroupsResponse, Refusal<SavingsError>> {
        let party = listed(admitted, request.party_id).map_err(refusal)?;
        let done = self.list_groups_flow(ctx, party, request).await;
        done.map_err(refusal)
    }
    async fn list_group_entries(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListGroupEntries>,
        request: ListGroupEntriesRequest,
    ) -> Result<ListGroupEntriesResponse, Refusal<SavingsError>> {
        let party = reader(admitted).map_err(refusal)?;
        let done = self.list_entries_flow(ctx, party, request).await;
        done.map_err(refusal)
    }
    flow!(acts prepare_group_contribution(op::PrepareGroupContribution, PrepareGroupContributionRequest) -> PrepareGroupContributionResponse = prepare_group_flow);
    flow!(acts request_group_payout(op::RequestGroupPayout, RequestGroupPayoutRequest) -> RequestGroupPayoutResponse = request_payout_flow);
    flow!(acts decide_group_request(op::DecideGroupRequest, DecideGroupRequestRequest) -> DecideGroupRequestResponse = decide_request_flow);
    flow!(writes open_vote(op::OpenVote, OpenVoteRequest) -> OpenVoteResponse = open_vote_flow);
    flow!(writes cast_vote(op::CastVote, CastVoteRequest) -> CastVoteResponse = cast_vote_flow);
    flow!(writes set_nominee(op::SetNominee, SetNomineeRequest) -> SetNomineeResponse = set_nominee_flow);
    flow!(acts release_deceased_share(op::ReleaseDeceasedShare, ReleaseDeceasedShareRequest) -> ReleaseDeceasedShareResponse = release_share_flow);
    flow!(writes freeze_group(op::FreezeGroup, FreezeGroupRequest) -> FreezeGroupResponse = freeze_group_flow);
    flow!(writes unfreeze_group(op::UnfreezeGroup, UnfreezeGroupRequest) -> UnfreezeGroupResponse = unfreeze_group_flow);
    async fn list_insurance_products(
        &self,
        _: &mut Context,
        _: &Admitted<op::ListInsuranceProducts>,
        request: ListInsuranceProductsRequest,
    ) -> Result<ListInsuranceProductsResponse, Refusal<SavingsError>> {
        self.list_products_flow(request).await.map_err(refusal)
    }
    async fn quote_policy(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::QuotePolicy>,
        request: QuotePolicyRequest,
    ) -> Result<QuotePolicyResponse, Refusal<SavingsError>> {
        let party = reader(admitted).map_err(refusal)?;
        let done = self.quote_policy_flow(ctx, party, request).await;
        done.map_err(refusal)
    }
    async fn list_policies(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPolicies>,
        request: ListPoliciesRequest,
    ) -> Result<ListPoliciesResponse, Refusal<SavingsError>> {
        let party = listed(admitted, request.party_id).map_err(refusal)?;
        let done = self.list_policies_flow(ctx, party, request).await;
        done.map_err(refusal)
    }
    async fn get_claim(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetClaim>,
        request: GetClaimRequest,
    ) -> Result<GetClaimResponse, Refusal<SavingsError>> {
        let party = reader(admitted).map_err(refusal)?;
        let done = self.get_claim_flow(ctx, party, &request.claim_id).await;
        done.map_err(refusal)
    }
    async fn buy_policy(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::BuyPolicy>,
        request: BuyPolicyRequest,
    ) -> Result<BuyPolicyResponse, Halt<SavingsError>> {
        let (once, party) = asker(admitted, &request).map_err(halt)?;
        if let Some(first) = self.earlier(ctx, &once).await.map_err(halt)? {
            return Ok(first);
        }
        let done = self.buy_policy_flow(ctx, &once, party, request).await;
        done.map_err(halt)
    }
    flow!(acts cancel_policy(op::CancelPolicy, CancelPolicyRequest) -> CancelPolicyResponse = cancel_policy_flow);
    flow!(acts set_auto_renew(op::SetAutoRenew, SetAutoRenewRequest) -> SetAutoRenewResponse = set_auto_renew_flow);
    flow!(acts file_claim(op::FileClaim, FileClaimRequest) -> FileClaimResponse = file_claim_flow);
    flow!(acts answer_claim(op::AnswerClaim, AnswerClaimRequest) -> AnswerClaimResponse = answer_claim_flow);
    async fn list_holdings(
        &self,
        _: &mut Context,
        admitted: &Admitted<op::ListHoldings>,
        request: ListHoldingsRequest,
    ) -> Result<ListHoldingsResponse, Refusal<SavingsError>> {
        let party = person(admitted).map_err(refusal)?;
        let done = self.list_holdings_flow(party, request).await;
        done.map_err(refusal)
    }
}
