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
kit_db::queries! {
    module = "reach", list = CONTRACT_QUERIES;
    /// Fixes the price of a sale; nothing where it is fixed already.
    write AddSale = "queries/add_sale.sql": (RowId, &'a str, &'a str, &'a str, i64) -> ();
    /// Product, currency and price of a sale.
    read ReadSale = "queries/read_sale.sql": (RowId) -> (String, String, i64);
    /// Books a late amount for charity; nothing where the charge is booked.
    write AddLate = "queries/add_late.sql": (RowId, RowId, &'a str, i64) -> ();
    /// Sale, currency and amount of a late amount.
    read ReadLate = "queries/read_late.sql": (RowId) -> (RowId, String, i64);
    /// The expected profit of a period.
    write AddProfit = "queries/add_profit.sql":
        (&'a str, &'a str, &'a str, &'a str, &'a str, i64) -> ();
    /// The actual profit of a period, once.
    write SetProfit = "queries/set_profit.sql": (&'a str, &'a str, &'a str, &'a str, i64) -> ();
    /// Expected and actual profit of a period.
    read ReadProfit = "queries/read_profit.sql":
        (&'a str, &'a str, &'a str, &'a str) -> (i64, Option<i64>);
}
kit_db::queries! {
    module = "reach", list = WINDOW_QUERIES;
    /// The window of a person and the state in it.
    read ReadMember = "queries/read_member.sql": (RowId) -> (String, String);
    /// Joins a window.
    write JoinWindow = "queries/join_window.sql": (RowId, &'a str, &'a str) -> ();
    /// Changes the state in the window.
    write SetMember = "queries/set_member.sql": (RowId, &'a str) -> ();
    /// Holds the window of one person until the transaction ends.
    write LockParty = "queries/lock_party.sql": (RowId) -> (RowId);
    /// Counts one refusal of a window.
    write CountRefusal = "queries/count_refusal.sql": (&'a str, &'a str, &'a str) -> ();
    /// Refused sales and refused categories of a period.
    read SumRefusals = "queries/sum_refusals.sql": (&'a str, &'a str, &'a str) -> (i64, i64);
    /// Late amounts for charity of a period, by currency.
    read SumCharity = "queries/sum_charity.sql": (&'a str, &'a str, &'a str) -> (String, i64);
    /// Profit of the periods that touch a period.
    read ListProfit = "queries/list_profit.sql": (&'a str, &'a str, &'a str)
        -> (String, String, String, String, i64, Option<i64>);
}
kit_db::queries! {
    module = "reach", list = MEASURE_QUERIES;
    /// Adds one to a count of today.
    write CountAccess = "queries/count_access.sql":
        (&'a str, &'a str, &'a str, bool, &'a str, i64, i64, i64) -> ();
    /// Counts of a period by group and task, without days below the floor.
    read ListAccess = "queries/list_access.sql": (&'a str, &'a str, i64)
        -> (String, String, String, bool, String, i64, i64, i64);
    /// Tries and successes of the last 30 days, and today.
    read RecentAccess = "queries/recent_access.sql": ()
        -> (String, String, String, String, bool, i64, i64, String);
    /// Removes everything that is kept of a person.
    write ForgetCustomer = "queries/forget_customer.sql": (RowId, &'a [String]) -> (RowId);
}
