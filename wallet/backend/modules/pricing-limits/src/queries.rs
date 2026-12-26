// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every statement of the module.
//!
//! The numbers of the locks are the order of the tables: counters before everything else.

use kit_db::{Checked, RowId};

/// Names of counters as columns: limit, scope, its value, measure, currency, period and end.
pub(crate) type KeyColumns<'a> = (
    &'a [&'a str],
    &'a [&'a str],
    &'a [&'a str],
    &'a [&'a str],
    &'a [&'a str],
    &'a [&'a str],
    &'a [i64],
);

kit_db::queries! {
    module = "pricing", list = ALL;
    /// Adds the counters that do not exist yet.
    write OpenCounters = "queries/open_counters.sql":
        (&'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str],
        &'a [i64]) -> ();
    /// Finds counters by their names: the place in the list from 1, and the key.
    read FindCounters = "queries/find_counters.sql":
        (&'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str],
        &'a [i64]) -> (i64, RowId);
    /// Locks counters, so that movements that need the same one follow each other.
    lock(300) LockCounters = "queries/lock_counters.sql": (&'a [RowId]) -> (RowId);
    /// What counters hold at a moment: used, reserved, oldest movement, receiver known.
    read ReadCounters = "queries/read_counters.sql":
        (&'a [RowId], &'a [Option<&'a str>], i64) -> (RowId, i64, i64, Option<i64>, bool);
    /// Opens the reservation of a movement, once.
    write AddReservation = "queries/add_reservation.sql":
        (RowId, &'a str, i64, &'a str, i64, &'a str, i64) -> ();
    /// Finds the reservation of a movement.
    read FindReservation = "queries/find_reservation.sql":
        (RowId) -> (String, i64, String, i64, String, i64, String);
    /// Takes a movement from its counters.
    write AddEntries = "queries/add_entries.sql":
        (RowId, &'a [RowId], &'a [i64], &'a [Option<i64>], &'a [Option<i64>],
        &'a [Option<&'a str>], &'a [bool], i64) -> ();
    /// The counters that a movement has taken from.
    read CountersOfMovement = "queries/counters_of_movement.sql": (RowId) -> (RowId);
    /// Ends a reservation or returns a confirmed one.
    write SettleReservation = "queries/settle_reservation.sql": (RowId, &'a str, &'a str) -> ();
    /// The own limits of a party.
    read OwnLimits = "queries/own_limits.sql":
        (&'a str) -> (String, String, Option<i64>, String, Option<i64>, Option<i64>);
    /// Adds an own limit without a value, or locks the one that is there.
    write AddOwnLimit = "queries/add_own_limit.sql": (&'a str, &'a str, &'a str, &'a str, i64) -> ();
    /// Changes an own limit.
    write WriteOwnLimit = "queries/write_own_limit.sql":
        (&'a str, &'a str, &'a str, Option<i64>, Option<i64>, Option<i64>, i64) -> ();
    /// The hours that a party has chosen.
    read OwnHours = "queries/own_hours.sql":
        (&'a str) -> (String, i64, i64, Option<i64>, Option<i64>);
    /// Adds the hours of the pack as the first choice, or locks the chosen ones.
    write AddOwnHours = "queries/add_own_hours.sql": (&'a str, &'a str, i64, i64, i64) -> ();
    /// Changes chosen hours.
    write WriteOwnHours = "queries/write_own_hours.sql":
        (&'a str, &'a str, i64, Option<i64>, Option<i64>, i64) -> ();
    /// Drops every waiting raise of an own limit.
    write CancelLimitRaises = "queries/cancel_limit_raises.sql": (&'a str, i64) -> ();
    /// Drops every waiting wider choice of hours.
    write CancelHourRaises = "queries/cancel_hour_raises.sql": (&'a str, i64) -> ();
    /// Grants a temporary limit.
    write AddTemporaryLimit = "queries/add_temporary_limit.sql":
        (&'a str, &'a str, i64, &'a str, i64, i64, &'a str, &'a str, &'a str) -> ();
    /// The temporary limits of a party that run.
    read TemporaryLimits = "queries/temporary_limits.sql": (&'a str, i64) -> (String, i64, String);
    /// Adds a pair in one direction.
    write AddRatePair = "queries/add_rate_pair.sql": (&'a str, &'a str) -> ();
    /// Stores a rate.
    write AddRate = "queries/add_rate.sql":
        (&'a str, &'a str, &'a str, &'a str, i64, i64, &'a str, i64, Option<&'a str>,
        Option<&'a str>) -> ();
    /// Lifts the suspension of a pair.
    write LiftSuspension = "queries/lift_suspension.sql": (&'a str, &'a str) -> ();
    /// Suspends a pair.
    write SuspendPair = "queries/suspend_pair.sql": (&'a str, &'a str, i64, &'a str) -> ();
    /// The newest rate of a pair in either direction.
    read NewestRate = "queries/newest_rate.sql":
        (&'a str, &'a str, i64) -> (String, String, String, String, i64, i64, bool);
    /// The newest rates of a pair.
    read ListRates = "queries/list_rates.sql":
        (&'a str, &'a str)
        -> (RowId, String, String, String, i64, i64, Option<String>, Option<String>);
    /// Makes a waiting rate usable.
    write ConfirmRate = "queries/confirm_rate.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str) -> ();
    /// The pair of a rate.
    read RatePairOf = "queries/rate_pair_of.sql": (RowId) -> (String, String);
    /// Keeps a reference rate.
    write AddReferenceRate = "queries/add_reference_rate.sql":
        (&'a str, &'a str, &'a str, &'a str) -> ();
    /// The reference rates of a day.
    read ReferenceRatesOfDay = "queries/reference_rates.sql": (&'a str) -> (String, String, String);
    /// Adds and locks positions.
    write AddPositions = "queries/add_positions.sql": (&'a [&'a str]) -> ();
    /// Adds what a movement changes.
    write AddPositionEntries = "queries/add_position_entries.sql":
        (RowId, &'a [&'a str], &'a [i64]) -> ();
    /// What a movement has changed.
    read PositionEntries = "queries/position_entries.sql": (RowId) -> (String, i64);
    /// Every open position.
    read Positions = "queries/positions.sql": () -> (String, i64);
    /// Adds the sum of a pair, or locks it.
    write OpenPairSum = "queries/open_pair_sum.sql": (&'a str, &'a str, &'a str, i64) -> ();
    /// What a pair has added up to.
    read PairSum = "queries/pair_sum.sql": (&'a str, &'a str, &'a str, i64) -> (i64, i64, i64);
    /// Adds the debts of parties, or locks them.
    write OpenDebts = "queries/open_debts.sql": (&'a [&'a str], &'a str) -> ();
    /// What parties owe.
    read Debts = "queries/debts.sql": (&'a [&'a str], &'a str) -> (String, i64);
    /// Books a commission.
    write AddCommission = "queries/add_commission.sql":
        (RowId, &'a str, &'a str, i64, &'a str, &'a str, i64, i64, i64, &'a str, Option<&'a str>,
        Option<i64>) -> ();
    /// The commission of a movement.
    read FindCommission = "queries/find_commission.sql":
        (RowId) -> (String, String, i64, i64, String);
    /// Adds the lines of a commission.
    write AddCommissionLines = "queries/add_commission_lines.sql":
        (RowId, &'a [&'a str], &'a [&'a str], &'a [i64], &'a [i64], &'a [i64]) -> ();
    /// Adds the taxes of a commission.
    write AddCommissionTaxes = "queries/add_commission_taxes.sql":
        (RowId, &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [i64]) -> ();
    /// The lines of a commission.
    read CommissionLines = "queries/commission_lines.sql":
        (RowId) -> (String, String, i64, i64, i64);
    /// The taxes of a commission.
    read CommissionTaxes = "queries/commission_taxes.sql": (RowId) -> (String, String, String, i64);
    /// What earlier returns have given back.
    read ReturnedBefore = "queries/returned_before.sql": (RowId) -> (i64,);
    /// Whether a return is known with this content.
    read FindReturn = "queries/find_return.sql": (RowId, RowId, i64) -> (bool,);
    /// Adds a return.
    write AddReturn = "queries/add_return.sql": (RowId, RowId, i64) -> ();
    /// Adds what a return takes back.
    write AddReturnLines = "queries/add_return_lines.sql":
        (RowId, RowId, &'a [&'a str], &'a [i64], &'a [i64], &'a [i64], &'a [i64]) -> ();
    /// Adds the taxes that a return takes back.
    write AddReturnTaxes = "queries/add_return_taxes.sql":
        (RowId, &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [i64]) -> ();
    /// What a return has taken.
    read ReturnLines = "queries/return_lines.sql": (RowId) -> (String, String, i64, i64, i64);
    /// The taxes of a return.
    read ReturnTaxes = "queries/return_taxes.sql": (RowId) -> (String, String, String, i64);
    /// Takes the key of a change, or finds its first answer.
    write TakeKey = "queries/take_key.sql": (&'a str, &'a str, RowId, &'a str)
        -> (String, Option<String>);
    /// Keeps the first answer of a key.
    write KeepAnswer = "queries/keep_answer.sql": (&'a str, &'a str, RowId, &'a str, &'a str)
        -> (String);
}

/// Every statement of the module, for the check against a migrated database.
pub const QUERIES: &[Checked] = ALL;
