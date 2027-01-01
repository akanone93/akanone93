// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

type Text<'a> = Option<&'a str>;

kit_db::queries! {
    module = "savings", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a str, &'a str) -> (String);
    write NewGoal = "queries/new_goal.sql":
        (RowId, RowId, Option<RowId>, RowId, &'a str, &'a str, i64, i64, Text<'a>, Text<'a>, bool,
         &'a str, &'a str, i64) -> (String, Option<RowId>);
    write SetPot = "queries/set_pot.sql": (RowId, RowId) -> ();
    read GoalById = "queries/goal_by_id.sql": (RowId) -> (String);
    read GoalsOf = "queries/goals_of.sql": (RowId, Option<RowId>, i64) -> (String);
    write ChangeGoal = "queries/change_goal.sql":
        (RowId, Option<RowId>, Text<'a>, Option<i64>, Option<i64>, Text<'a>, Text<'a>, Option<bool>) -> (String);
    write CloseGoal = "queries/close_goal.sql": (RowId) -> ();
    write AskExit = "queries/ask_exit.sql": (RowId, RowId, i64) -> (String);
    write TakeBackExit = "queries/take_back_exit.sql": (RowId, RowId) -> (String);
    write HandOver = "queries/hand_over.sql": (RowId) -> (i64);
    write HoldsGoal = "queries/holds_goal.sql": (RowId, RowId) -> (bool);
    write NoteEntry = "queries/note_entry.sql": (RowId, RowId, i64, &'a str) -> (RowId);
    write ReachGoal = "queries/reach_goal.sql": (RowId, i64) -> (i64);
    read NetSaved = "queries/net_saved.sql": (RowId, &'a str) -> (i64);
    write PlanMandate = "queries/plan_mandate.sql":
        (RowId, Option<RowId>, &'a str, &'a str) -> (String);
    write ApplyRule = "queries/apply_rule.sql": (&'a str) -> (String);
    write EndRules = "queries/end_rules.sql": (RowId, Option<RowId>) -> (i64);
    write RetireMandates = "queries/retire_mandates.sql": () -> (String);
    write MandateEnded = "queries/mandate_ended.sql": (RowId) -> (String);
    write PlanRuns = "queries/plan_runs.sql": (&'a str, &'a str) -> (i64);
    write PlanRoundups = "queries/plan_roundups.sql": (&'a str) -> (i64);
    write NotePayment = "queries/note_payment.sql": (RowId, RowId, i64, &'a str) -> (String);
    write NoteReturn = "queries/note_return.sql": (RowId) -> (String);
    write NoteIncome = "queries/note_income.sql": (RowId, RowId, i64, &'a str) -> (String);
    write ClaimRun = "queries/claim_run.sql": (RowId, &'a str) -> (String);
    write SendRun = "queries/send_run.sql": (RowId, &'a str, i64) -> (String);
    write FinishRun = "queries/finish_run.sql":
        (RowId, &'a str, &'a str, Text<'a>, Option<RowId>, i64) -> (String);
    read RuleById = "queries/rule_by_id.sql": (RowId) -> (String);
    write RuleInTx = "queries/rule_in_tx.sql": (RowId) -> (String);
    read RulesOf = "queries/rules_of.sql": (RowId) -> (String);
    read PlannedRules = "queries/planned_rules.sql": (Option<RowId>) -> (String);
    read OpenRuns = "queries/open_runs.sql": () -> (String);
    write NoteDays = "queries/note_days.sql": (&'a str) -> (i64);
    write ClaimPosting = "queries/claim_posting.sql":
        (RowId, RowId, &'a str, &'a str, i64, i64) -> (String);
    write FinishPosting = "queries/finish_posting.sql": (RowId, Option<RowId>) -> (String);
    write NoteRate = "queries/note_rate.sql": (&'a str, i64, &'a str) -> (String);
    read InterestTotals = "queries/interest_totals.sql": (RowId, &'a str) -> (String);
    read InterestGoals = "queries/interest_goals.sql": (Option<RowId>, Option<RowId>) -> (String);
    read OpenPostings = "queries/open_postings.sql": (Option<RowId>) -> (String);
    read StatementDays = "queries/statement_days.sql": (RowId, &'a str, &'a str) -> (String);
    read StatementPostings = "queries/statement_postings.sql":
        (RowId, &'a str, &'a str) -> (String);
    read Notices = "queries/notices.sql": () -> (String);
    write NewDeposit = "queries/new_deposit.sql": (&'a str) -> (String);
    write SettleDeposit = "queries/settle_deposit.sql": (RowId, &'a str, &'a str) -> (String);
    write ClaimClosing = "queries/claim_closing.sql":
        (RowId, &'a str, i64, i64, i64, &'a str) -> (String);
    write EndClosing = "queries/end_closing.sql": (RowId, bool) -> (String);
    write ChooseMaturity = "queries/choose_maturity.sql": (RowId, &'a str, &'a str) -> (String);
    write Mature = "queries/mature.sql": (&'a str) -> (String);
    write NoteMaturing = "queries/note_maturing.sql": (&'a str, i64) -> (String);
    write SetCertificate = "queries/set_certificate.sql": (RowId, RowId) -> (String);
    write DepositInTx = "queries/deposit_in_tx.sql": (RowId) -> (String);
    write RenewDeposit = "queries/renew_deposit.sql": (RowId, RowId) -> (String);
    read DepositByKey = "queries/deposit_by_key.sql": (&'a str) -> (String);
    read DepositById = "queries/deposit_by_id.sql": (RowId) -> (String);
    read DepositByCode = "queries/deposit_by_code.sql": (&'a str) -> (String);
    read DepositsOf = "queries/deposits_of.sql": (RowId, Option<RowId>, i64) -> (String);
    read WaitingDeposits = "queries/waiting_deposits.sql": () -> (String);
    write NewGroup = "queries/new_group.sql":
        (RowId, &'a str, RowId, &'a str, RowId, &'a str, &'a str) -> (String);
    write SetGroupWallet = "queries/set_group_wallet.sql":
        (RowId, RowId) -> (String);
    write ProposeGroupRules = "queries/propose_rules.sql":
        (RowId, RowId, &'a str, &'a str, &'a str) -> (String);
    write InviteParty = "queries/invite.sql":
        (RowId, RowId, RowId, &'a str, i64, bool) -> (String);
    write AcceptRules = "queries/accept.sql":
        (RowId, RowId, i64, &'a str) -> (String);
    write CancelGroupNow = "queries/cancel_group.sql":
        (RowId, RowId, bool) -> (String);
    write OpenBallot = "queries/open_vote.sql":
        (RowId, RowId, RowId, &'a str, Option<RowId>, Text<'a>, &'a str, &'a str) -> (String);
    write CastBallot = "queries/cast_vote.sql":
        (RowId, RowId, bool, &'a str) -> (String);
    read GroupView = "queries/group_view.sql":
        (RowId) -> (String);
    write GroupViewTx = "queries/group_view_tx.sql":
        (RowId) -> (String);
    read VoteView = "queries/vote_view.sql":
        (RowId) -> (String);
    write VoteViewTx = "queries/vote_view_tx.sql":
        (RowId) -> (String);
    write VoteOfKey = "queries/vote_of_key.sql":
        (&'a str) -> (String);
    read VotesOf = "queries/votes_of.sql":
        (RowId) -> (String);
    read GroupsOf = "queries/groups_of.sql":
        (RowId, Option<RowId>, i64) -> (String);
    write AskPayout = "queries/ask_payout.sql":
        (RowId, RowId, RowId, &'a str, RowId, i64, Option<RowId>, i64, &'a str) -> (String);
    write Decide = "queries/decide.sql":
        (RowId, RowId, bool, &'a str, &'a str, i64) -> (String);
    write ClaimRequest = "queries/claim_request.sql":
        (RowId, i64, &'a str) -> (String);
    write FinishLine = "queries/finish_line.sql":
        (RowId, RowId, Option<RowId>) -> (String);
    write NoteContribution = "queries/note_contribution.sql":
        (RowId, RowId, RowId, i64) -> (String);
    write LeaveGroupNow = "queries/leave_group.sql":
        (RowId, RowId, bool, i64) -> (String);
    write FollowVote = "queries/follow_vote.sql":
        (RowId, i64) -> (String);
    write NameNominee = "queries/set_nominee.sql":
        (RowId, RowId, RowId) -> (String);
    write MemberDied = "queries/member_died.sql":
        (RowId,) -> (String);
    write ReleaseShare = "queries/release_share.sql":
        (RowId, RowId, RowId, RowId, i64, &'a str) -> (String);
    write SetFrozen = "queries/set_frozen.sql":
        (RowId, bool) -> (String);
    write MarkDispute = "queries/mark_dispute.sql":
        (RowId, bool) -> (String);
    write CloseGroupNow = "queries/close_group.sql":
        (RowId,) -> (String);
    write TickGroup = "queries/tick.sql":
        (RowId, &'a str, i64, i64, i64) -> (String);
    read MayContribute = "queries/may_contribute.sql":
        (RowId, RowId, i64, i64, i64) -> (String);
    read RequestView = "queries/request_view.sql":
        (RowId, i64) -> (String);
    write RequestViewTx = "queries/request_view_tx.sql":
        (RowId, i64) -> (String);
    read RequestsOf = "queries/requests_of.sql":
        (RowId, i64) -> (String);
    read ApprovedBy = "queries/approved_by.sql":
        (RowId,) -> (String);
    read WaitingLines = "queries/waiting_lines.sql":
        (RowId,) -> (String);
    read ExecutingRequests = "queries/executing_requests.sql":
        () -> (String);
    read OpenGroups = "queries/open_groups.sql":
        (Option<RowId>,) -> (String);
    read CloseReady = "queries/close_ready.sql":
        (RowId,) -> (String);
    read EntriesOf = "queries/entries_of.sql":
        (RowId, Option<RowId>, i64) -> (String);
    write NewQuote = "queries/new_quote.sql": (&'a str) -> (String);
    write NewPolicy = "queries/new_policy.sql": (&'a str) -> (String);
    write ActivatePolicy = "queries/activate_policy.sql": (&'a str) -> (String);
    write EndPolicy = "queries/end_policy.sql": (&'a str) -> (String);
    write PlanRenewal = "queries/plan_renewal.sql": (&'a str) -> (String);
    write SetRenewal = "queries/set_renewal.sql": (&'a str) -> (String);
    write EndRenewal = "queries/end_renewal.sql": (&'a str) -> (String);
    write MandateGone = "queries/mandate_gone.sql": (&'a str) -> (String);
    write ClaimPremium = "queries/claim_premium.sql": (&'a str) -> (String);
    write EndPremium = "queries/end_premium.sql": (&'a str) -> (String);
    write NoteUnpaid = "queries/note_unpaid.sql": (&'a str) -> (String);
    write AskCancel = "queries/ask_cancel.sql": (&'a str) -> (String);
    write RefuseCancel = "queries/refuse_cancel.sql": (&'a str) -> (String);
    write NewClaim = "queries/new_claim.sql": (&'a str) -> (String);
    write MoveClaim = "queries/move_claim.sql": (&'a str) -> (String);
    write NoteEnquiry = "queries/note_enquiry.sql": (&'a str) -> (String);
    write AnswerClaim = "queries/answer_claim.sql": (&'a str) -> (String);
    write NotePaymentOfInsurer = "queries/note_payment_of_insurer.sql": (&'a str) -> (String);
    write EndPayment = "queries/end_payment.sql": (&'a str) -> (String);
    read Whose = "queries/whose.sql": (RowId) -> (String);
    read QuoteByRef = "queries/quote_by_ref.sql": (&'a str) -> (String);
    read PolicyById = "queries/policy_by_id.sql": (RowId) -> (String);
    read PolicyByKey = "queries/policy_by_key.sql": (&'a str) -> (String);
    read PoliciesOf = "queries/policies_of.sql": (RowId, Option<RowId>, i64) -> (String);
    read PoliciesOpen = "queries/policies_open.sql": (Option<RowId>) -> (String);
    read MandatesEnding = "queries/mandates_ending.sql": () -> (String);
    read ClaimById = "queries/claim_by_id.sql": (RowId) -> (String);
    read ClaimByKey = "queries/claim_by_key.sql": (&'a str) -> (String);
    read ClaimsDue = "queries/claims_due.sql": (&'a str) -> (String);
    read PaymentsOpen = "queries/payments_open.sql": () -> (String);
    read QuoteOfPolicy = "queries/quote_of_policy.sql": (RowId) -> (String);
    read HeldOf = "queries/held_of.sql": (RowId) -> (String);
    read WalletUses = "queries/wallet_uses.sql": (RowId) -> (String, String, String);
}
