// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database refuses to the role of the module, for runs and returns.

use crate::world::World;

const CAUSE: &str = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.SubmitReport', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const RUN: &str = "00000000-0000-4000-8000-000000000001";

/// Writes as the role of the module; whether the database took it.
fn write(world: &World, statement: &str) -> bool {
    let run = [
        "BEGIN",
        CAUSE,
        "SET LOCAL ROLE report_write",
        statement,
        "COMMIT",
    ];
    world.db.psql("postgres", &run).is_ok()
}

fn run_row(id: &str, state: &str, digest: &str) -> String {
    format!(
        "INSERT INTO report.run (id, definition_code, definition_version, period_from,
             period_to, request_digest, state)
         VALUES ('{id}', 'wallet_returns', 1, '2026-11-01', '2026-11-30', sha256('{digest}'),
             '{state}')"
    )
}

fn refused(world: &World, statements: &[&str]) {
    for statement in statements {
        assert!(!write(world, statement), "taken: {statement}");
    }
}

fn taken(world: &World, statements: &[&str]) {
    for statement in statements {
        assert!(write(world, statement), "refused: {statement}");
    }
}

// Verifies: RPT-023, RPT-024, RPT-013.
#[tokio::test]
async fn a_run_has_no_part_of_a_file_and_a_released_file_stays() {
    let world = World::new().await;
    let other = "00000000-0000-4000-8000-000000000002";
    refused(&world, &[&run_row(RUN, "ready", "a")]);
    taken(&world, &[&run_row(RUN, "queued", "a")]);
    refused(
        &world,
        &[
            &run_row(other, "queued", "a"),
            "UPDATE report.run SET sha256 = sha256('f'), line_count = 1",
            "UPDATE report.run SET state = 'ready', sha256 = sha256('f'), line_count = 1",
        ],
    );
    taken(&world, &["UPDATE report.run SET state = 'running'"]);
    refused(&world, &["UPDATE report.run SET state = 'ready'"]);
    taken(
        &world,
        &["UPDATE report.run SET state = 'ready', sha256 = sha256('f'), line_count = 1"],
    );
    refused(
        &world,
        &[
            "UPDATE report.run SET sha256 = sha256('g')",
            "UPDATE report.run SET line_count = 2",
            "UPDATE report.run SET state = 'queued', sha256 = NULL, line_count = NULL",
            "UPDATE report.run SET period_to = '2026-12-01'",
            "DELETE FROM report.run",
        ],
    );
}

// Verifies: RPT-030, RPT-032, RPT-033, RPT-036.
// Example: RPT-032/a.
#[tokio::test]
async fn a_return_is_approved_by_another_person_for_one_file_and_sent_once() {
    let world = World::new().await;
    taken(
        &world,
        &[
            &run_row(RUN, "queued", "a"),
            "UPDATE report.run SET state = 'running'",
        ],
    );
    taken(
        &world,
        &["UPDATE report.run SET state = 'ready', sha256 = sha256('f'), line_count = 1"],
    );
    let obligation = "INSERT INTO report.submission (id, obligation_code, due_at, state)
        VALUES (gen_random_uuid(), 'wallet_returns', '2027-01-15', 'open')";
    taken(&world, &[obligation]);
    let attach = |hash: &str| {
        format!(
            "UPDATE report.submission SET state = 'prepared', report_id = '{RUN}',
                 sha256 = sha256('{hash}'), preparer = 'stf_1'"
        )
    };
    let approve = "UPDATE report.submission SET state = 'approved', approver = 'stf_2'";
    refused(&world, &[obligation, &attach("x"), approve]);
    taken(&world, &[&attach("f")]);
    refused(
        &world,
        &[
            "UPDATE report.submission SET state = 'approved', approver = 'stf_1'",
            "UPDATE report.submission SET state = 'sending'",
        ],
    );
    taken(&world, &[approve]);
    refused(
        &world,
        &[
            "UPDATE report.submission SET sha256 = sha256('g')",
            "UPDATE report.submission SET approver = 'stf_3'",
            "UPDATE report.submission SET state = 'submitted', receipt_ref = 'r1'",
        ],
    );
    taken(&world, &["UPDATE report.submission SET state = 'sending'"]);
    refused(
        &world,
        &["UPDATE report.submission SET state = 'submitted'"],
    );
    taken(
        &world,
        &["UPDATE report.submission SET state = 'submitted', receipt_ref = 'r1'"],
    );
    refused(
        &world,
        &[
            "UPDATE report.submission SET state = 'sending', receipt_ref = NULL",
            "UPDATE report.submission SET receipt_ref = 'r2'",
            "DELETE FROM report.submission",
        ],
    );
}

// Verifies: RPT-012, RPT-013.
#[tokio::test]
async fn a_released_report_gets_no_more_lines() {
    let world = World::new().await;
    let line = |n: u8| {
        format!(
            "INSERT INTO report.run_line (run_id, n, line_key, records)
             VALUES ('{RUN}', {n}, 'k{n}', 1)"
        )
    };
    taken(&world, &[&run_row(RUN, "queued", "a")]);
    refused(&world, &[&line(1)]);
    taken(&world, &["UPDATE report.run SET state = 'running'"]);
    taken(&world, &[&line(1)]);
    taken(&world, &["UPDATE report.run SET data_as_of = now()"]);
    refused(
        &world,
        &[
            &line(2),
            "UPDATE report.run SET data_as_of = now() + interval '1 day'",
            "UPDATE report.run_line SET records = 2",
            "DELETE FROM report.run_line",
        ],
    );
}
