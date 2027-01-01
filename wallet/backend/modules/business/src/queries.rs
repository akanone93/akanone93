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
    read Told = "queries/told.sql": (&'a str, Option<&'a str>, Option<&'a str>) -> (String,);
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
    write ClearOld = "queries/clear_old.sql": (i64,) -> (i32,);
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
         &'a str, bool) -> (String,);
    write OrderFacts = "queries/order_facts.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (Option<String>,);
    write WithdrawTheOrder = "queries/withdraw_order.sql":
        (&'a str, &'a str, &'a str) -> (String,);
    write Comment = "queries/add_comment.sql":
        (&'a str, &'a str, &'a str, &'a str, bool) -> (i32,);
    write TakeCall = "queries/take_call.sql":
        (&'a str, &'a str, &'a str, &'a str, i32) -> (Option<String>,);
    write RevokeSoftware = "queries/revoke_technical_user.sql":
        (&'a str, &'a str, &'a str) -> (String,);
    read SoftwareRows = "queries/technical_users.sql": (&'a str, Option<&'a str>) -> (String,);
    read SoftwareOrder = "queries/software_order.sql": (&'a str, &'a str) -> (String,);
    write TakeNotices = "queries/take_notices.sql": (i32,) -> (String,);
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
        (&'a str, &'a str, &'a str, Option<&'a str>, bool) -> (String,);
    write SupplierPage = "queries/list_suppliers.sql": (&'a str, Option<&'a str>) -> (String,);
    write MandateHindrance = "queries/mandate_hindrance.sql":
        (&'a str, &'a str, &'a str, i32) -> (Option<String>,);
    write UploadMandate = "queries/upload_mandate.sql":
        (&'a str, &'a str, &'a str, i32) -> (String,);
    write OneMandate = "queries/get_mandate.sql": (&'a str, &'a str)
        -> (Option<String>, Option<String>);
    write ConfirmTheMandate = "queries/confirm_mandate.sql":
        (&'a str, &'a str, &'a str, &'a str, i64) -> (String,);
    write EndUpload = "queries/end_upload.sql":
        (Option<&'a str>, &'a str, &'a str) -> (String,);
    write MandatePage = "queries/list_mandates.sql":
        (Option<&'a str>, &'a str, Option<&'a str>) -> (String,);
    write MandatesDue = "queries/mandates_due.sql": (i32,) -> (String,);
    write SettleMandate = "queries/settle_mandate.sql": (&'a str, bool, i32) -> (String,);
    write MandateTold = "queries/mandate_told.sql": (&'a str,) -> (bool,);
    read OwnOptions = "queries/own_options.sql": (&'a str,) -> (String,);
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
    write TakePart = "queries/file_take_part.sql": (&'a str, &'a [u8]) -> (String,);
    write MakeFile = "queries/file_make.sql": (&'a str, &'a str, &'a str) -> (Option<String>,);
    write DropUpload = "queries/file_drop_upload.sql": (&'a str, &'a str) -> (Option<String>,);
    write UploadParts = "queries/file_parts.sql": (&'a str, &'a str) -> (i32, Option<Vec<u8>>);
    write FileSource = "queries/file_source.sql": (&'a str,) -> (String, String);
    write FileHead = "queries/file_head.sql": (&'a str, Option<&'a str>) -> (Option<String>,);
    write FileItems = "queries/file_items.sql": (&'a str,) -> (String,);
    write FilePage = "queries/file_page.sql": (&'a str, i32, i64) -> (String,);
    write FileShown = "queries/file_sums.sql": (&'a str,) -> (String,);
    read ListFileRows = "queries/file_list.sql":
        (&'a str, Option<&'a str>, Option<&'a [&'a str]>, Option<&'a str>,
            Option<&'a [&'a str]>) -> (String,);
    write RejectFile = "queries/file_reject.sql": (&'a str, &'a str, &'a [i32]) -> (Option<String>,);
    write PutLines = "queries/file_put_lines.sql":
        (&'a str, &'a str, &'a str, i32) -> (String,);
    write PriceFile = "queries/file_price.sql": (&'a str, i64, &'a str, i64) -> (bool,);
    write FileLine = "queries/file_line.sql": (&'a str, i32) -> (String,);
    write CorrectTheLine = "queries/file_correct.sql":
        (&'a str, &'a str, i32, &'a str, i32) -> (String,);
    write LeaveOut = "queries/file_leave_out.sql": (&'a str, &'a str, i32, &'a str) -> (String,);
    write SubmitTheFile = "queries/file_submit.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>) -> (String,);
    write ReturnFile = "queries/file_return.sql": (&'a str,) -> (Option<String>,);
    write UncoveredFile = "queries/file_uncovered.sql": (&'a str, &'a str) -> (String,);
    write BeginSend = "queries/file_begin_send.sql": (&'a str,) -> (bool,);
    write LineResult = "queries/file_line_result.sql":
        (&'a str, i32, &'a str, &'a str, Option<&'a str>) -> (Option<String>,);
    write FinishFile = "queries/file_finish.sql": (&'a str,) -> (Option<String>,);
    write AnnouncedDebit = "queries/debit_announced.sql": (&'a str, i32) -> (bool,);
    write BeginDebits = "queries/debit_begin_file.sql": (&'a str,) -> (bool,);
    write BeginDebit = "queries/debit_begin.sql":
        (&'a str, i32, Option<i32>, Option<i32>, Option<i32>) -> (String,);
    write DebitResult = "queries/debit_result.sql":
        (&'a str, i32, &'a str, Option<&'a str>) -> (Option<String>,);
    write SettledDebit = "queries/debit_settled.sql":
        (&'a str, i32, &'a str, i32, Option<i32>) -> (String,);
    write ReturnedDebit = "queries/debit_returned.sql":
        (&'a str, i32, i64, &'a str) -> (String,);
    write HeldDebit = "queries/debit_held.sql": (&'a str, i32) -> (bool,);
    write BookedDebit = "queries/debit_booked.sql": (&'a str, i32, i64) -> (String,);
    write ReleasedDebit = "queries/debit_released.sql": (&'a str, i32) -> (Option<String>,);
    write DebitWatch = "queries/debit_watch.sql": (i32,) -> (String,);
    write DebitFiles = "queries/debit_files.sql": (i32,) -> (String,);
    write DebitWork = "queries/debit_work.sql": (&'a str,) -> (String,);
    write DebitContent = "queries/debit_content.sql": (&'a str,) -> (String,);
    write PutDebitLines = "queries/debit_put_lines.sql":
        (&'a str, &'a str, &'a str, i32, i32) -> (String,);
    write PutMandate = "queries/mandate_put.sql": (&'a str, &'a str, i32) -> (String,);
    write EndMandate = "queries/mandate_end.sql": (&'a str, &'a str) -> (bool,);
    write ScheduleFile = "queries/file_schedule.sql": (&'a str,) -> (Option<String>,);
    write StopTheFile = "queries/file_stop.sql":
        (&'a str, &'a str, Option<&'a [i32]>) -> (String,);
    write CopyFile = "queries/file_copy.sql":
        (&'a str, &'a str, &'a str, &'a str, bool) -> (String,);
    write CopyLines = "queries/file_copy_lines.sql": (&'a str, bool) -> (String,);
    write RefuseFile = "queries/file_refuse.sql": (&'a str,) -> (Option<String>,);
    write TakeEnded = "queries/take_ended.sql": () -> (String,);
    write Untaken = "queries/untaken.sql": (&'a str,) -> (String,);
    write ReviewRun = "queries/review_run.sql": (i64, i64) -> (String,);
    write ConfirmTheUsers = "queries/confirm_users.sql":
        (&'a str, &'a str, &'a [&'a str]) -> (String,);
    write RecordAction = "queries/record_action.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (String,);
    read Attention = "queries/attention.sql": (&'a str, &'a str) -> (String,);
    read AuditRows = "queries/audit_list.sql": (&'a str, Option<&'a str>) -> (String,);
    write StartClosure = "queries/start_closure.sql": (&'a str, &'a str) -> (String,);
    read ClosureFacts = "queries/closure_facts.sql": (&'a str,) -> (Option<String>,);
    write CloseAccount = "queries/close_account.sql": (&'a str,) -> (String,);
    write ChangeOwners = "queries/change_owners.sql":
        (&'a str, &'a [&'a str], &'a str) -> (String,);
    read WalletUses = "queries/wallet_uses.sql": (&'a str,) -> (String, String, String);
}
