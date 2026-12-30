// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "operations", list = ALL;
    read OpenItemOf = "queries/open_item_of.sql": (&'a str, &'a str) -> (String, String);
    write OpenView = "queries/open_view.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str, &'a str, i64, &'a str, &'a str) -> (i64, i64);
    read ReadView = "queries/read_view.sql":
        (RowId, &'a str) -> (String, i64, i64, String, String, String);
    read LiveView = "queries/live_view.sql": (&'a str, &'a str) -> (String);
    write CloseView = "queries/close_view.sql": (RowId, &'a str) -> ();
    write CountReveal = "queries/count_reveal.sql":
        (RowId, RowId, &'a str, &'a str, &'a str, i32) -> ();
    read ListViewRows = "queries/list_views.sql":
        (&'a str, Option<RowId>) -> (String, i64, String, String);
    write NewAction = "queries/new_action.sql":
        (RowId, &'a str, &'a str, &'a str, Option<RowId>, Option<&'a str>, i16, &'a str, RowId,
            &'a str, Option<&'a str>, &'a [u8], &'a [u8]) -> ();
    read ActionByKey = "queries/action_by_key.sql": (&'a str, RowId) ->
        (RowId, String, String, String, i16, String, RowId, String, Option<String>, Vec<u8>, String);
    read ActionById = "queries/action_by_id.sql": (RowId) ->
        (RowId, String, String, String, i16, String, RowId, String, Option<String>, Vec<u8>, String);
    write MoveAction = "queries/move_action.sql":
        (RowId, &'a str, &'a str, Option<&'a str>, Option<&'a str>) -> ();
    read ClaimedItem = "queries/claimed_item.sql":
        (&'a str, &'a str, i64) -> (String, Option<String>, String, String);
    read ListItems = "queries/list_items.sql":
        (&'a [String], i32, Option<&'a str>, Option<&'a str>) ->
        (String, String, Option<String>, i16, String, i64, String,
            Option<String>, Option<i64>, String, i64, Option<String>, String);
    read ItemRow = "queries/item_row.sql":
        (&'a str, i64) -> (String, String, Option<String>, String, String, Option<String>, i64,
            bool);
    write SetItem = "queries/set_item.sql":
        (&'a str, &'a str, Option<&'a str>, Option<&'a str>, i64) -> ();
    write AddComment = "queries/add_comment.sql": (&'a str, &'a str, &'a str) -> ();
    write AddLink = "queries/add_link.sql": (&'a str, &'a str) -> ();
    read Comments = "queries/comments.sql": (&'a str) -> (String);
    read Links = "queries/links.sql": (&'a str) -> (String);
    read DecidedBefore = "queries/decided_before.sql": (&'a str, &'a str) -> (String);
    write AddDecided = "queries/add_decided.sql": (&'a str, &'a str) -> ();
    read Proposal = "queries/proposal.sql":
        (&'a str) -> (Option<String>, Option<String>, Option<String>);
    write Propose = "queries/propose.sql": (&'a str, &'a str, &'a str, &'a str, i64) -> ();
    write FinishItem = "queries/finish_item.sql": (&'a str, &'a str, &'a str, &'a str, i64) -> ();
    write ReturnToQueue = "queries/return_item.sql": (&'a str, i64) -> ();
    take TellOverdue = "queries/tell_overdue.sql": () -> (String, String, String);
    take EscalateDue = "queries/escalate_due.sql": (i64) -> (String, String, String);
    read QueueStats = "queries/queue_stats.sql":
        (&'a [String]) -> (String, i64, i64, i64, i64, i64, i64);
    write WriteAudit = "queries/write_audit.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, &'a str, &'a str, &'a [String], &'a str,
            Option<&'a str>, &'a str, &'a str) -> ();
    read ListAuditRows = "queries/list_audit.sql":
        (&'a [String], &'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>,
            Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<i64>, Option<i64>,
            Option<i64>) -> (String, i64, String, String, Vec<String>, Option<String>, String);
    read AuditCursor = "queries/audit_cursor.sql": (&'a str, &'a [String]) -> (i64);
    read VerifyChain = "queries/verify_chain.sql": (i64, i64, i64) -> (i64, Option<i64>);
    read AuditHashes = "queries/audit_hashes.sql": (&'a [i64]) -> (i64, Vec<u8>);
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a [u8]) -> (String, Option<String>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a [u8], Option<&'a str>) -> (String);
    write CountSearch = "queries/count_search.sql": (RowId, &'a str, &'a str, i32) -> ();
    write KeepResult = "queries/keep_result.sql": (RowId, i32, Option<&'a str>) -> ();
    write PutItem = "queries/put_item.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, i16, &'a str, Option<i64>, i64) -> ();
    read ItemOrigin = "queries/item_origin.sql": (&'a str) -> (String, String, Option<String>);
    write WithdrawItem = "queries/withdraw_item.sql": (&'a str, &'a [String]) -> (String, String, Option<String>, String);
    write FreeIdle = "queries/free_idle.sql": (i64) -> ();
    take ClaimFirst = "queries/claim_first.sql": (&'a [String], &'a str) -> (String, String, String, Option<String>, String);
    read ItemHolder = "queries/item_holder.sql": (&'a str) -> (String, Option<String>);
    read OpenItems = "queries/open_items.sql": (&'a [String]) -> (String, Option<String>);
    read ReadItem = "queries/read_item.sql":
        (&'a str, i32) -> (String, String, Option<String>, i16, String, i64, String,
            Option<String>, Option<i64>, String, i64, Option<String>);
    read OwnParties = "queries/own_parties.sql": (&'a [String], &'a str, &'a str) -> (String);
    write MarkDelivered = "queries/mark_delivered.sql": (i64,) -> ();
    read Undelivered = "queries/undelivered.sql": () -> (i64, Vec<u8>, String, i64);
    read Unanswered = "queries/unanswered.sql": (i64,) -> (RowId,);
    write ForeignAudit = "queries/foreign_audit.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, &'a [String], &'a str, Option<&'a str>,
            &'a str, &'a str) -> ();
    read ReadAdjustment = "queries/read_adjustment.sql": (RowId, &'a str) ->
        (RowId, String, String, String, String, i64, Vec<String>, Vec<bool>, Vec<i64>,
            Vec<String>, String, Vec<u8>, String, Option<String>, Option<String>, bool);
    read ListAdjustmentRows = "queries/list_adjustment_rows.sql":
        (&'a str, Option<&'a str>, RowId) ->
        (RowId, String, String, String, String, i64, Vec<String>, Vec<bool>, Vec<i64>,
            Vec<String>, String, Vec<u8>, String, Option<String>, Option<String>, bool);
    write NewAdjustment = "queries/new_adjustment.sql":
        (RowId, &'a str, &'a str, &'a str, &'a [String], &'a str, i64, &'a [i64], i16,
            &'a [String], &'a [bool], &'a [i64], &'a [String], &'a str, &'a [u8], i64) -> ();
    read WindowSum = "queries/window_sum.sql":
        (RowId, &'a str, i64, &'a str, &'a str, &'a [String], &'a [String]) -> (i64,);
    read ItemExists = "queries/item_exists.sql": (&'a str,) -> (String,);
    write EndAdjustment = "queries/end_adjustment.sql": (RowId, &'a str, &'a str) -> ();
    write AddAmount = "queries/add_amount.sql":
        (RowId, RowId, &'a str, &'a str, i64, i32) -> (bool,);
    read AmountTries = "queries/amount_tries.sql": (RowId, &'a str) -> (i64,);
    read Related = "queries/related.sql": (&'a str, &'a str, &'a str, &'a [String]) -> (bool,);
    write ApproveRow = "queries/approve_row.sql": (RowId, &'a str, &'a str) -> ();
    write PostRow = "queries/post_row.sql": (RowId, &'a str, Option<&'a str>) -> ();
    take ExpireAdjustments = "queries/expire_adjustments.sql": () -> (RowId,);
    read AdjustmentReport = "queries/adjustment_report.sql":
        (i64,) -> (RowId, String, String, String, i64, Vec<String>);
    write KeepValue = "queries/keep_value.sql":
        (&'a str, &'a [String], &'a [String], &'a [String]) -> (i64,);
    read KnownValues = "queries/known_values.sql": (&'a str,) -> (String, i64);
    write AddChecklist = "queries/add_checklist.sql":
        (&'a str, &'a str, &'a str, &'a [String], &'a [String]) -> (i64,);
    read ReadChecklist = "queries/read_checklist.sql":
        (&'a str, &'a str) -> (Vec<String>, Vec<String>);
    write TakeChecklistAlert = "queries/take_checklist_alert.sql": (&'a str, &'a str) -> ();
    write AddNote = "queries/add_note.sql": (RowId, &'a str, &'a str, &'a str, &'a str) -> ();
    read ReadNote = "queries/read_note.sql":
        (RowId,) -> (String, String, String, String, Option<String>);
    write AckNote = "queries/ack_note.sql": (RowId, &'a str) -> ();
    read DayNotes = "queries/day_notes.sql":
        (&'a str,) -> (RowId, String, String, String, String, Option<String>);
    write AddAnnouncement = "queries/add_announcement.sql":
        (RowId, &'a [String], &'a [u8], i64, i64, bool, &'a str) -> ();
    read ShownAnnouncements = "queries/shown_announcements.sql":
        (&'a str,) -> (RowId, Vec<u8>, bool);
    write PutFilterRow = "queries/put_filter.sql": (RowId, &'a str, &'a str, &'a str, &'a [String]) -> ();
    read FilterId = "queries/filter_id.sql": (&'a str, &'a str) -> (RowId,);
    write EndFilterRow = "queries/end_filter.sql": (RowId, &'a str) -> ();
    read ListFilterRows = "queries/list_filters.sql": (&'a str) -> (RowId, String, String, Vec<String>);
    write AddLinkOfStaff = "queries/add_link_of_staff.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str, i64, Option<i64>, &'a str) -> ();
    read LinkConfirmed = "queries/link_confirmed.sql": (&'a str, &'a str, &'a str) -> (bool,);
    write TakeProbe = "queries/take_probe.sql": () -> (i64,);
    write AddExport = "queries/add_export.sql":
        (RowId, &'a str, &'a str, i32, &'a [u8], &'a [u8], i64, i64) -> (i64,);
    read ReadExport = "queries/read_export.sql":
        (RowId,) -> (RowId, String, String, i32, bool, i64, Option<Vec<u8>>, Vec<u8>, i64);
    read ListExportRows = "queries/list_export_rows.sql": (&'a str, bool, RowId) -> (RowId, String, String, i32, bool, i64);
    write AddDownload = "queries/add_download.sql": (RowId, RowId, &'a str) -> ();
    write ExpireExports = "queries/expire_exports.sql": () -> ();
    read AuditRows = "queries/audit_rows.sql":
        (i64,) -> (String, i64, String, String, String, Vec<String>);
    write AddPresence = "queries/add_presence.sql": (RowId, &'a str) -> (i64,);
    read ReadPresence = "queries/read_presence.sql": (RowId,) -> (RowId,);
    write AddBulk = "queries/add_bulk.sql":
        (RowId, &'a str, &'a str, i16, &'a [u8], i32, &'a str) -> ();
    write AddBulkRows = "queries/add_bulk_rows.sql": (RowId, &'a [String], &'a [String]) -> ();
    read ReadBulk = "queries/read_bulk.sql": (RowId,) -> (RowId, String, String, i16, i32, String, String, i64, i64);
    read ListBulkRows = "queries/list_bulk_rows.sql": (RowId,) -> (RowId, String, String, i16, i32, String, String, i64, i64);
    read PendingRows = "queries/pending_rows.sql": (RowId,) -> (i32, String, String);
    read BulkRows = "queries/bulk_rows.sql": (RowId,) -> (i32, String, String);
    read BulkResults = "queries/bulk_results.sql": (RowId,) -> (i32, String);
    write ApproveBulkRow = "queries/approve_bulk_row.sql": (RowId, &'a str) -> ();
    write SetBulkRow = "queries/set_bulk_row.sql": (RowId, i32, &'a str) -> ();
    write FinishBulk = "queries/finish_bulk.sql": (RowId,) -> ();
}
