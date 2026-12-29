// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The positions, statements, runs and exceptions of the samples, written by the owner of the
//! database.

use settlement::*;

use crate::database::owner;
use crate::far::{ACCOUNT_1000, BANK, DAY, entry, statement};
use crate::world::World;

const BILLER: &str = "bil_01m8qedc00e008000000000001";
const RUN: &str = "rec_01m8qedc00e008000000000001";
const AT: &str = "2026-12-01T09:15:04.120Z";

fn put(world: &World, table: &str, columns: &str, values: &str) {
    let row = format!(
        "INSERT INTO settlement.{table} (cause_id, {columns}) VALUES (gen_random_uuid(), {values})"
    );
    owner(world, table, &row);
}

/// A statement two days before, so that one is missing in between.
fn earlier(world: &World) {
    let columns = "source, account_id, kind, number, version, business_date, currency, opening, \
         closing, total_debit, total_credit, line_count, covers_from, covers_to, origin, raw_hash, \
         watched, complete, follows";
    let values = format!(
        "'{BANK}', '{ACCOUNT_1000}', 'account_statement', '2026-332', 1, '2026-11-28', 'ETB', \
         900000, 900000, 0, 0, 0, '2026-11-27T21:00:00Z', '2026-11-28T21:00:00Z', 'call', \
         decode(repeat('d3', 32), 'hex'), false, true, true"
    );
    put(world, "statement", columns, &values);
}

fn compared(world: &World) {
    let columns = "id, source, account_id, kind, number, version, business_date, currency, \
         opening, closing, total_debit, total_credit, line_count, covers_from, covers_to, origin, \
         raw_hash, watched, complete, follows, state";
    let values = format!(
        "'00000000-0000-4000-8000-000000000031', '{BANK}', '{ACCOUNT_1000}', 'account_statement', \
         '2026-334', 1, '{DAY}', 'ETB', 1000000, 1040000, 0, 40000, 1, '2026-11-29T21:00:00Z', \
         '2026-11-30T21:00:00Z', 'call', decode(repeat('d4', 32), 'hex'), false, true, true, \
         'compared'"
    );
    put(world, "statement", columns, &values);
    let columns = "id, rule";
    put(
        world,
        "match",
        columns,
        "'00000000-0000-4000-8000-000000000041', '2'",
    );
    let columns = "statement_row, position, external_ref, movement_reference, side, amount, \
         booked_at, value_date, result, match_row";
    let values = "1, 1, 'FT26334XYZ', 'K7QM-4T2X-9PW', 'credit', 40000, '2026-11-30T14:00:00Z', \
         '2026-11-30', 'matched', 1";
    put(world, "statement_line", columns, values);
}

fn difference(world: &World, number: u32, (kind, due, charged): (&str, &str, bool), state: &str) {
    let columns = "id, kind, source, business_date, amount, currency, movement_id, statement_row, \
         position, opened_at, due_at, customer_charged, subject, state, resolution";
    let how = if state == "resolved" {
        "'match'"
    } else {
        "NULL"
    };
    let values = format!(
        "'exc_01m8qedc00e00800000000000{number}', '{kind}', '{BANK}', '{DAY}', 500, 'ETB', \
         'mov_01m8qedc00e008000000000012', 1, 2, '{AT}', '{due}', {charged}, 'line/{number}', \
         '{state}', {how}"
    );
    put(world, "exception", columns, &values);
}

fn finished(world: &World, given: &str) {
    let columns = "id, source, business_date, state, taken, step, sums";
    let values = format!(
        "'{RUN}', '{BANK}', '{DAY}', 'finished', true, 9, '{{\"matched\": [{{\"count\": \"1\", \
         \"amount\": {{\"currencyCode\": \"ETB\", \"minorUnits\": \"40000\"}}}}]}}'"
    );
    put(world, "run", columns, &values);
    if given == "a booking of the day is prepared" {
        let columns = "name, belongs, purpose, side, amount, currency, account_id";
        let values =
            format!("'{RUN}/1', '{RUN}', 'settled', 'credit', 40000, 'ETB', '{ACCOUNT_1000}'");
        put(world, "posting", columns, &values);
    }
}

/// What the sample finds in the database.
pub(crate) fn stored(world: &World, given: &str) {
    let columns = "counterparty, currency, owed_to_us, owed_by_us, in_flight, exposure, cap, \
         seen, state, changed_at";
    let values = format!("'{BILLER}', 'ETB', 0, 1200000, 50000, 0, 600000000, 1, 'normal', '{AT}'");
    put(world, "position", columns, &values);
    let columns = "day, purpose, counterparty, currency, amount, account_id, destination_id";
    let values = format!(
        "'2026-12-01', 'net_payment', '{BILLER}', 'ETB', 1200000, '{ACCOUNT_1000}', 'dst-7'"
    );
    put(world, "proposal", columns, &values);
    finished(world, given);
    let open = ("amount_differs", "2026-12-04T14:00:00Z", false);
    let charged = ("contradicts_final", "2026-12-02T14:00:00Z", true);
    match given {
        "a statement was compared" => compared(world),
        "a difference is open" | "a later statement has explained the difference" => {
            compared(world);
            let state = if given == "a difference is open" {
                "open"
            } else {
                "resolved"
            };
            difference(world, 1, open, state);
        }
        "a customer has paid for a difference" => {
            compared(world);
            difference(world, 2, charged, "open");
        }
        "a statement is missing in between" => earlier(world),
        _ => {}
    }
}

/// The register and the bank as the sample needs them.
pub(crate) fn around(world: &World, given: &str) {
    let mut parts = world.parts.state();
    let account = |id: &str, whose: &str| crate::world::entry(id, whose, "pty_1");
    parts
        .accounts
        .insert("dst-7".to_owned(), account("dst-7", BILLER));
    parts
        .accounts
        .insert("dst-8".to_owned(), account("dst-8", "institution"));
    parts.accounts.insert("dst-90".to_owned(), {
        let mut unknown = account("dst-90", BILLER);
        unknown.active = false;
        unknown
    });
    let mut own = entry(1, "K7QM-4T2X-9PW", 40_000);
    "FT26334XYZ".clone_into(&mut own.external_ref);
    let mut fetched: (Head, Vec<Entry>) = statement(1_000_000, vec![own]);
    if given == "a statement is missing in between" {
        fetched.0.before = Some("2026-333".to_owned());
    }
    parts.far.statements.push(fetched);
    parts.far.signed_by_hand = given != "only one person has signed";
}
