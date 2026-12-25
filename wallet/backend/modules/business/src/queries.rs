// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::queries;

queries! {
    module = "business", list = ALL;
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str) -> (String,);
    write MemberFor = "queries/member_for.sql":
        (&'a str, &'a str, bool) -> (Option<String>,);
    read GetAccountRecord = "queries/get_account.sql": (&'a str,) -> (String,);
    read ListAccountRows = "queries/list_accounts.sql":
        (Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<&'a str>) -> (String,);
    read ListUserRows = "queries/list_users.sql": (&'a str, Option<&'a str>) -> (String,);
    read ListChangeRows = "queries/list_changes.sql": (&'a str, Option<&'a str>) -> (String,);
    read MemberState = "queries/member_state.sql": (&'a str, &'a str) -> (String,);
    read Invitation = "queries/invitation.sql": (&'a str, &'a str) -> (String, String, bool);
    write SuspendMember = "queries/suspend_member.sql": (&'a str, &'a str, &'a str) -> (String,);
    write GiveUp = "queries/give_up.sql": (&'a str, &'a str) -> (String,);
    write Propose = "queries/propose.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str, i64) -> (String,);
    write DecideTheChange = "queries/decide_change.sql":
        (&'a str, &'a str, &'a str, bool, &'a str) -> (String,);
    write ApplyDue = "queries/apply_due.sql": (&'a str,) -> (String,);
    read DueChanges = "queries/due_changes.sql": () -> (String,);
    write Withdraw = "queries/withdraw_change.sql": (&'a str, &'a str, &'a str) -> (String,);
    write Accept = "queries/accept_invitation.sql": (&'a str, &'a str, &'a str) -> (String,);
    write ExpireInvitations = "queries/expire_invitations.sql": () -> (i32,);
    write ResetAdmin = "queries/reset_administrator.sql":
        (&'a str, &'a str, &'a str, &'a str, bool, i64) -> (String,);
    write SetStatus = "queries/set_status.sql":
        (&'a str, bool, &'a str, Option<&'a str>) -> (String,);
    write CreateAccount = "queries/create_account.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, &'a [&'a str], &'a str) -> (Option<String>,);
    read Unwalleted = "queries/unwalleted.sql": (&'a str,) -> (bool,);
    write AddWallet = "queries/add_wallet.sql": (&'a str, &'a str) -> (String,);
    read Unrelated = "queries/unrelated.sql": (&'a str,) -> (String,);
    write SetRelations = "queries/set_relations.sql":
        (&'a str, &'a [&'a str], &'a [&'a str]) -> (String,);
    write PartyChanged = "queries/party_changed.sql": (&'a str, bool) -> (String,);
    write RelationEnded = "queries/relation_ended.sql": (&'a str,) -> (Option<String>,);
    read OpenTasks = "queries/open_tasks.sql":
        () -> (String, String, String, String, Option<String>, Option<String>, Option<bool>);
    write TaskDone = "queries/task_done.sql": (&'a str,) -> (String,);
}
