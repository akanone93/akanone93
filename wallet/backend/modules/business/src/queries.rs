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
    write CreateInvoiceRow = "queries/invoice_create.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str) -> (String,);
    write ChangeInvoiceRow = "queries/invoice_change.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String,);
    write SendInvoiceRow = "queries/invoice_send.sql":
        (&'a str, &'a str, &'a [u8], &'a str, &'a str, &'a str) -> (String,);
    write CreditInvoiceRow = "queries/invoice_credit.sql":
        (&'a str, &'a str, Option<i64>, Option<&'a str>, &'a str, bool, &'a str) -> (String,);
    write MatchPaymentRow = "queries/invoice_match.sql":
        (&'a str, &'a str, &'a str, &'a [&'a str], &'a str) -> (String,);
    write OpenInvoiceRow = "queries/invoice_open.sql": (&'a [u8],) -> (Option<String>,);
    read InvoiceHead = "queries/invoice_head.sql":
        (&'a str, &'a [&'a str], &'a str) -> (String,);
    read InvoiceGet = "queries/invoice_get.sql":
        (&'a str, &'a [&'a str], &'a str) -> (String,);
    read InvoiceList = "queries/invoice_list.sql":
        (&'a str, &'a [&'a str], Option<&'a str>, Option<&'a str>) -> (String,);
    read UnmatchedList = "queries/unmatched_list.sql":
        (&'a str, &'a [&'a str], Option<&'a str>) -> (String,);
    write PaymentBook = "queries/payment_book.sql":
        (&'a str, &'a str, i64, &'a str, Option<&'a str>, kit_db::At) -> (String,);
    write PaymentReturn = "queries/payment_return.sql": (&'a str, &'a str) -> (String,);
    read RegistrationDue = "queries/registration_due.sql":
        () -> (String, Option<i32>, String, String, String);
    write RegistrationDone = "queries/registration_done.sql": (&'a str,) -> (String,);
    write RemindersTake = "queries/reminders_take.sql": (&'a [i32],) -> (i32,);
    read NoticesOpen = "queries/notices_open.sql":
        () -> (String, String, String, String, String, i32, String, i64, String);
    write NoticesDone = "queries/notices_done.sql": (&'a [&'a str],) -> (i32,);
    write CollectionCreate = "queries/collection_create.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str) -> (String,);
    write CollectionChange = "queries/collection_change.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String,);
    write CollectionClose = "queries/collection_close.sql":
        (&'a str, &'a str, bool, &'a str) -> (String,);
    read CollectionHead = "queries/collection_head.sql":
        (&'a str, &'a [&'a str], &'a str) -> (String,);
    read CollectionList = "queries/collection_list.sql":
        (&'a str, &'a [&'a str], Option<&'a str>) -> (String,);
    read CollectionGet = "queries/collection_get.sql":
        (&'a str, &'a [&'a str], &'a str, Option<&'a str>) -> (String,);
    write ExportAsk = "queries/export_ask.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str) -> (String,);
    read ExportsAsked = "queries/exports_asked.sql":
        () -> (String, String, String, String, String);
    write ExportMade = "queries/export_made.sql": (&'a str, &'a [u8], &'a str, i64) -> (String,);
    read ExportGet = "queries/export_get.sql":
        (&'a str, &'a [&'a str], &'a str)
        -> (String, Option<Vec<u8>>, Option<String>, String);
    write ExportFetched = "queries/export_fetched.sql": (&'a str, &'a str) -> (String,);
    read DeliveryList = "queries/delivery_list.sql": (&'a str,) -> (String,);
    write DeliveryPlan = "queries/delivery_plan.sql": () -> (i32,);
    read DeliveryOpen = "queries/delivery_open.sql":
        (i64,) -> (String, String, String, String, String, String, String, String, bool);
    write DeliveryDone = "queries/delivery_done.sql": (&'a str,) -> (String,);
    read PositionIncome = "queries/position_income.sql":
        (Option<&'a str>,) -> (String, String, String, i32, i64, String);
    read PositionDays = "queries/position_days.sql": () -> (String,);
    read PositionFloors = "queries/position_floors.sql":
        (Option<&'a str>,) -> (String, i64, String, Vec<String>);
    write FloorSet = "queries/floor_set.sql":
        (&'a str, Option<i64>, Option<&'a str>, &'a str) -> (String,);
    write PositionWarn = "queries/position_warn.sql": (&'a str, &'a str) -> (bool,);
}
