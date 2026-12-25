// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

/// Mode, light, calendar, reading aloud, spoken digits, USSD and version.
pub(crate) type PreferenceRow = (String, String, String, bool, bool, Option<String>, i64);

kit_db::queries! {
    module = "reach", list = ALL;
    /// Whether a customer has chosen USSD or has refused it.
    read UssdChoice = "queries/ussd_choice.sql": (RowId) -> (Option<String>);
    /// The preferences of a person.
    read ReadPreference = "queries/read_preference.sql": (RowId)
        -> (String, String, String, bool, bool, Option<String>, i64);
    /// Writes the preferences over the version that was read; nothing if it has moved.
    write SavePreference = "queries/save_preference.sql":
        (RowId, i64, &'a str, &'a str, &'a str, bool, bool, Option<&'a str>) -> (i64);
    /// Takes the key of a change, or finds its first answer.
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, &'a str)
        -> (String, Option<String>);
    /// Keeps the first answer of a key.
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str, &'a str)
        -> (String);
}
kit_db::queries! {
    module = "reach", list = TEXT_QUERIES;
    /// Notes a missing text; the day where it is the first time that day.
    write NoteMissing = "queries/note_missing.sql": (&'a str, &'a str) -> (String);
    /// Notes that a person was told of a language; no row where they were told before.
    write NoteNotice = "queries/note_notice.sql": (RowId, &'a str) -> ();
}
