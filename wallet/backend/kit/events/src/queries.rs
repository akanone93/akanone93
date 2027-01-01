// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The queries on the tables of the events, which every module has.

use kit_db::{At, Digest, RowId, Trace};

kit_db::shared_queries! {
    list = shared_checks;
    /// Writes an event and tells its subscribers.
    write WriteEvent = "queries/write_event.sql":
        (&'a str, &'a str, Trace, &'a str, &'a [&'a str]) -> (RowId, i64);
    /// Takes a subject with events for a subscriber.
    take TakeDelivery = "queries/take_delivery.sql":
        (&'a [&'a str], At, At) -> (String, String, i64, i64, i32, i64);
    /// The next events of a subject.
    read FindEvents = "queries/find_events.sql":
        (&'a str, i64, &'a [&'a str]) -> (RowId, String, i64, At, Trace, RowId, String, Digest);
    /// The begin of the oldest change that is still under way.
    read RunningSince = "queries/running_since.sql": () -> (At);
    /// The oldest event that a subscriber has not got.
    read OldestOpen = "queries/oldest_open.sql": (&'a str) -> (Option<At>);
    /// Notes that a subscriber has an event.
    write PassEvent = "queries/pass_event.sql": (&'a str, &'a str, i64, i64, Option<At>) -> ();
    /// Notes that a subscriber does not have an event.
    write RefuseEvent = "queries/refuse_event.sql":
        (&'a str, &'a str, i64, RowId, &'a str, &'a str, Option<At>, Option<At>) -> ();
    /// The list of failed deliveries.
    read FindFailed = "queries/find_failed.sql":
        (&'a str, &'a str) -> (String, String, RowId, String, i32, String, At, i64);
    /// Tries failed deliveries again.
    take RepeatFailed = "queries/repeat_failed.sql": (&'a str, Option<&'a str>) -> (String);
    /// Notes that an event is handled.
    write NoteEvent = "queries/note_event.sql": (&'a str, &'a str, i64, RowId) -> (i64);
    /// The last event that was handled.
    read FindNoted = "queries/find_noted.sql": (&'a str, &'a str) -> (i64, RowId);
    /// Removes old events.
    take ForgetEvents = "queries/forget_events.sql": (At) -> (RowId);
}
