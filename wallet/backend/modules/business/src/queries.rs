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
    write Requirement = "queries/requirement.sql":
        (&'a str, Option<&'a str>, &'a str, i64, &'a str, bool, bool) -> (Option<String>,);
    write CreateOrder = "queries/create_order.sql": (&'a str,) -> (String,);
    write ChangeOrder = "queries/change_order.sql": (&'a str, &'a str, i64) -> (String,);
    write CastVote = "queries/cast_vote.sql":
        (&'a str, &'a str, &'a str, bool, i32, &'a str, Option<&'a str>, Option<&'a str>,
         &'a str) -> (String,);
    write OrderFacts = "queries/order_facts.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (Option<String>,);
    write WithdrawTheOrder = "queries/withdraw_order.sql":
        (&'a str, &'a str, &'a str) -> (String,);
    write Comment = "queries/add_comment.sql": (&'a str, &'a str, &'a str, &'a str) -> (i32,);
    write OrderEnd = "queries/order_end.sql": (&'a str,) -> (Option<String>,);
    write StartRelease = "queries/start_release.sql": (&'a str, &'a str) -> (Option<String>,);
    write Released = "queries/released.sql": (&'a str, bool) -> (bool,);
    write Handed = "queries/handed.sql": (&'a str,) -> (Option<String>,);
    write FinishOrder = "queries/finish_order.sql": (&'a str, &'a str) -> (bool,);
    write ExpireOrders = "queries/expire_orders.sql": (i32,) -> (String,);
    write RemindOrders = "queries/remind_orders.sql": (i64, i64, i32) -> (String,);
    read OpenOrders = "queries/open_orders.sql": (&'a str,) -> (String,);
    write KeepProof = "queries/keep_proof.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str) -> (Option<String>,);
    write Tighten = "queries/tighten.sql": (&'a str, &'a str, &'a str, &'a str) -> (bool,);
    write TryTheRules = "queries/try_rules.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>) -> (String,);
    write Pending = "queries/pending.sql": (Option<&'a str>, &'a str) -> (Option<String>,);
    write PutSupplier = "queries/put_supplier.sql":
        (bool, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str) -> (String,);
    write ConfirmTheSupplier = "queries/confirm_supplier.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, i64) -> (String,);
    write RemoveTheSupplier = "queries/remove_supplier.sql":
        (&'a str, &'a str, &'a str) -> (String,);
    write SupplierOf = "queries/supplier_of.sql":
        (&'a str, Option<&'a str>, &'a str) -> (Option<String>,);
    write ActivateSuppliers = "queries/activate_suppliers.sql": (i32,) -> (i32,);
    write OneOrder = "queries/get_order.sql": (Option<&'a str>, &'a str) -> (Option<String>,);
    write OrderPage = "queries/list_orders.sql":
        (&'a str, Option<&'a str>, Option<&'a str>, &'a [&'a str], &'a [&'a str],
         &'a [&'a str]) -> (String,);
    write WaitingPage = "queries/list_waiting.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>) -> (String,);
    write SupplierPage = "queries/list_suppliers.sql": (&'a str, Option<&'a str>) -> (String,);
    read OwnOptions = "queries/own_options.sql": (&'a str,) -> (String,);
}
