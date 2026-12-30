// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module. A row is one JSON text that the database builds.

use kit_db::RowId;

kit_db::queries! {
    module = "accounts", list = ALL;
    read LinksOfParty = "queries/links_of_party.sql": (&'a str) -> (String);
    read LinksOfId = "queries/links_of_id.sql": (&'a str, Option<&'a str>) -> (String);
    read PartiesOfRef = "queries/parties_of_ref.sql": (&'a str, &'a str) -> (String);
    read BankClosed = "queries/bank_closed.sql": (&'a str, &'a str) -> (bool);
    write MakeLink = "queries/make_link.sql": (&'a str) -> (Option<String>, bool);
    write KeepReading = "queries/keep_reading.sql": (&'a str) -> ();
    write TellStale = "queries/tell_stale.sql": (RowId) -> ();
    write SetStatus = "queries/set_status.sql":
        (&'a str, &'a str, &'a str, Option<&'a str>, Option<&'a str>, i64) -> (i64);
    write RemoveRelated = "queries/remove_related.sql": (&'a str) -> (String);
    write RemoveClosed = "queries/remove_closed.sql": (i64) -> (String);
    write RemoveLink = "queries/remove_link.sql": (RowId) -> ();
    write DropIndex = "queries/drop_index.sql": (&'a [RowId]) -> ();
    write DropOlder = "queries/drop_older.sql": (&'a [RowId]) -> ();
    write SetNickname = "queries/set_nickname.sql": (RowId, Option<&'a [u8]>) -> ();
    write SetHidden = "queries/set_hidden.sql": (RowId, bool) -> ();
    write SetOrder = "queries/set_order.sql": (&'a str, &'a str) -> ();
    write CompleteTo = "queries/complete_to.sql": (&'a str, &'a str, i64) -> ();
    write SeeEntries = "queries/see_entries.sql": (&'a str, &'a str, &'a str) -> (String);
    write Categorise = "queries/categorise.sql": (&'a str, &'a str) -> ();
    read ListEntries = "queries/list_entries.sql":
        (RowId, &'a str, i64, Option<i64>, bool, i64, Option<RowId>, i64) -> (String);
    read EntryById = "queries/entry_by_id.sql": (RowId, Option<&'a str>) -> (String);
    read SearchEntries = "queries/search_entries.sql":
        (&'a str, &'a str, i64, i64, Option<RowId>, i64) -> (String);
    write SetNote = "queries/set_note.sql": (RowId, &'a str, Option<&'a [u8]>) -> ();
    write DropNoteTerms = "queries/drop_note_terms.sql": (RowId, &'a str) -> ();
    write AddNoteTerms = "queries/add_note_terms.sql": (RowId, &'a str, &'a str) -> ();
    read OlderOf = "queries/older_of.sql": (RowId) -> (bool);
    write AskOlder = "queries/ask_older.sql": (RowId) -> ();
    read WaitingOlder = "queries/waiting_older.sql": () -> (String);
    write OlderReady = "queries/older_ready.sql": (RowId) -> ();
    write OlderTried = "queries/older_tried.sql": (&'a [RowId]) -> ();
    read Preferences = "queries/preferences.sql": (&'a str) -> (String);
    write SetPreferences = "queries/set_preferences.sql":
        (&'a str, bool, &'a str, &'a str, bool) -> ();
    write AddDocument = "queries/add_document.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str, &'a str, &'a [u8], &'a [u8],
         &'a str, i64) -> ();
    read ReceiptOf = "queries/receipt_of.sql": (&'a str, &'a str, &'a str) -> (String);
    read DocumentByToken = "queries/document_by_token.sql": (&'a [u8]) -> (String);
    read DocumentByCode = "queries/document_by_code.sql": (&'a str) -> (String);
    read DocumentsOf = "queries/documents_of.sql":
        (&'a str, &'a str, i64, Option<&'a str>, i64) -> (String);
    read LinksOfMovement = "queries/links_of_movement.sql": (&'a str, Option<&'a str>) -> (String);
    write CountVerification = "queries/count_verification.sql": (&'a str, i32) -> (bool);
    write PaperChange = "queries/paper_change.sql": (&'a str, &'a str) -> (Option<String>);
    read PaperReading = "queries/paper_reading.sql": (&'a str, &'a str) -> (Option<String>);
    write TakeKey = "queries/take_key.sql":
        (&'a str, &'a str, RowId, &'a str) -> (String, Option<Vec<u8>>);
    write KeepAnswer = "queries/keep_answer.sql":
        (&'a str, &'a str, RowId, &'a str, &'a [u8]) -> ();
}
