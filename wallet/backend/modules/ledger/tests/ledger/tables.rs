// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database itself refuses, whoever asks.

use kit_db::unused_files;

use crate::world::World;

/// Statements of somebody with the rights of the module, or of the owner of the tables, in a
/// transaction with a cause.
fn refused(world: &World, user: &str, role: &str, statement: &str) -> String {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'ledger.Post', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = format!("SET LOCAL ROLE {role}");
    world
        .db
        .psql(user, &["BEGIN", cause, &role, statement, "COMMIT"])
        .unwrap_err()
}

// Verifies: ARC-020, ARC-021, LED-019.
#[tokio::test(flavor = "multi_thread")]
async fn every_query_fits_the_database_and_every_file_is_used() {
    let world = World::new().await;
    let checked = kit_db::check_queries(&mut world.context(), ledger::QUERIES).await;
    assert_eq!(checked, Ok(Vec::new()));
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let unused = unused_files(folder, "queries", ledger::QUERIES).unwrap();
    assert_eq!(unused, Vec::<String>::new());
}

// Verifies: LED-019, LED-061.
// Verifies: ARC-029.
#[tokio::test(flavor = "multi_thread")]
async fn no_role_of_a_part_can_write_a_table() {
    let world = World::new().await;
    let tables = world.db.ask(
        "SELECT string_agg(relname, ' ' ORDER BY relname) FROM pg_class
         WHERE relnamespace = 'ledger'::regnamespace AND relkind IN ('r', 'p')
            AND relname NOT LIKE 'kit\\_%'",
    );
    assert!(tables.split(' ').count() > 15);
    for table in tables.split(' ') {
        for verb in ["DELETE FROM", "TRUNCATE"] {
            for role in ["ledger_write", "ledger_read"] {
                let answer = refused(&world, "engine", role, &format!("{verb} ledger.{table}"));
                assert!(answer.contains("42501"), "{role} {verb} {table}: {answer}");
            }
        }
    }
    let rights = world.db.ask(
        "SELECT count(*) FROM pg_class AS c, pg_roles AS r, unnest('{INSERT,UPDATE,DELETE}'::text[])
         AS p WHERE c.relnamespace = 'ledger'::regnamespace AND c.relkind IN ('r', 'p')
         -- The module writes its own events into the tables of the kit; nobody else does.
         AND NOT (c.relname LIKE 'kit\\_%' AND r.rolname = 'ledger_write')
         AND r.rolname IN ('engine', 'ledger_write', 'ledger_read', 'wallet_part')
         AND has_table_privilege(r.oid, c.oid, p)",
    );
    assert_eq!(rights, "0");
}

// Verifies: LED-019, LED-084, LED-090.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_cannot_change_or_remove_what_is_posted() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let journal = world.post(&world.transfer("one", wallet, bank, 5)).await;
    assert!(journal.is_ok());
    let fixed = [
        "journal",
        "line",
        "journal_key",
        "journal_2026_03",
        "line_2026_03",
    ];
    for table in fixed {
        for statement in [
            format!("UPDATE ledger.{table} SET business_date = business_date"),
            format!("DELETE FROM ledger.{table}"),
            format!("TRUNCATE ledger.{table} CASCADE"),
        ] {
            let answer = refused(&world, "wallet_owner", "wallet_owner", &statement);
            assert!(answer.contains("does not allow"), "{statement}: {answer}");
        }
    }
    // Kept for `ledger.retention`: the database removes none of it, whatever its age.
    for table in ["block", "block_journal", "day_balance", "day_total"] {
        for verb in ["DELETE FROM", "TRUNCATE"] {
            let tail = if verb == "TRUNCATE" { " CASCADE" } else { "" };
            let statement = format!("{verb} ledger.{table}{tail}");
            let answer = refused(&world, "wallet_owner", "wallet_owner", &statement);
            assert!(answer.contains("does not allow"), "{statement}: {answer}");
        }
    }
    world.agrees();
}

/// The first lines of a journal that somebody writes past the function.
const BY_HAND: &str = "INSERT INTO ledger.journal (id, source_key, movement_id, rule, kind, \
    business_date, value_date, posted_at, line_count) VALUES \
    ('01890000-0000-7000-8000-0000000000a1', 'by-hand', '01890000-0000-7000-8000-0000000000a2', \
    'r:1', 'transfer', '2026-03-10', '2026-03-10', '2026-03-10', 2);";

fn lines(values: &[(kit_ids::LedgerAccountId, &str, i64)]) -> String {
    let rows: Vec<String> = values
        .iter()
        .zip(1..)
        .map(|((account, side, amount), no)| {
            let id = u128::from_be_bytes(account.to_bytes());
            format!(
                "('01890000-0000-7000-8000-0000000000a1', {no}, '{id:032x}', '{side}', {amount}, \
                 'ETB', {}, {amount}, '2026-03-10', '2026-03-10')",
                100 + no
            )
        })
        .collect();
    format!(
        "INSERT INTO ledger.line (journal_id, line_no, account_id, side, amount, currency, \
         account_seq, balance_after, business_date, posted_at) VALUES {};",
        rows.join(", ")
    )
}

// Verifies: LED-010, LED-011, LED-012, LED-015, LED-017.
#[tokio::test(flavor = "multi_thread")]
async fn the_tables_refuse_a_wrong_journal_also_from_their_owner() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let key = "INSERT INTO ledger.journal_key (source_key, journal_id, business_date) VALUES \
               ('by-hand', '01890000-0000-7000-8000-0000000000a1', '2026-03-10');";
    let whole = lines(&[(wallet, "debit", 5), (bank, "credit", 5)]);
    let cases = [
        (
            format!(
                "{BY_HAND} {key} {}",
                lines(&[(wallet, "debit", 5), (bank, "credit", 4)])
            ),
            "journal_balanced",
        ),
        (
            format!(
                "{BY_HAND} {key} {}",
                lines(&[(wallet, "debit", 0), (bank, "credit", 0)])
            ),
            "line_amount_above_zero",
        ),
        (
            format!(
                "{BY_HAND} {key} {}",
                lines(&[
                    (wallet, "debit", 5),
                    (bank, "credit", 3),
                    (bank, "credit", 2)
                ])
            ),
            "journal_whole",
        ),
        (format!("{BY_HAND} {key}"), "journal_whole"),
        (format!("{BY_HAND} {whole}"), "journal_whole"),
        (whole.clone(), "journal_whole"),
        (
            format!("{BY_HAND} {key} {}", whole.replace("'ETB'", "'USD'")),
            "line_fits_account",
        ),
        (
            format!("{BY_HAND} {key} {}", whole.replace("101", "1")),
            "duplicate key",
        ),
        (
            format!("{BY_HAND} {key} {whole}").replace("2026-03-10", "2026-03-11"),
            "journal_whole",
        ),
    ];
    let before = world.stored();
    for (statement, rule) in cases {
        let answer = refused(&world, "wallet_owner", "wallet_owner", &statement);
        assert!(answer.contains(rule), "{rule}: {answer}");
    }
    assert_eq!(world.stored(), before);
}

// Verifies: LED-001, LED-004, LED-005, LED-080.
#[tokio::test(flavor = "multi_thread")]
async fn the_tables_refuse_wrong_accounts_balances_and_days() {
    let world = World::new().await;
    let (_, _) = world.funded(500).await;
    let cases = [
        (
            "UPDATE ledger.balance SET booked_debit = 501 WHERE lowest = 0",
            "balance_not_below_policy",
        ),
        (
            "UPDATE ledger.balance SET held = 501 WHERE lowest = 0",
            "balance_not_below_policy",
        ),
        (
            "UPDATE ledger.account SET currency = 'USD'",
            "account_fixed",
        ),
        ("UPDATE ledger.account SET code = '2001'", "account_fixed"),
        (
            "UPDATE ledger.account SET normal_side = 'debit' WHERE code = '2000'",
            "account_fixed",
        ),
        ("DELETE FROM ledger.account", "does not allow"),
        (
            "INSERT INTO ledger.day (business_date, state) VALUES ('2026-03-11', 'open')",
            "day_one_open",
        ),
        ("UPDATE ledger.day SET state = 'closing'", "day_one_open"),
        ("UPDATE ledger.day SET state = 'closed'", "day_order"),
        ("DELETE FROM ledger.day", "does not allow"),
    ];
    for (statement, rule) in cases {
        let answer = refused(&world, "wallet_owner", "wallet_owner", statement);
        assert!(answer.contains(rule), "{statement}: {answer}");
    }
}

// Verifies: QLT-018. Each part of a ledger table that grows holds exactly one month.
#[tokio::test(flavor = "multi_thread")]
async fn the_parts_of_growing_tables_hold_one_month_each() {
    let world = World::new().await;
    let parts = "FROM pg_inherits i
         JOIN pg_class p ON p.oid = i.inhparent AND p.relkind = 'p'
         JOIN pg_class c ON c.oid = i.inhrelid AND c.relkind IN ('r', 'p')
         CROSS JOIN LATERAL (SELECT regexp_match(pg_get_expr(c.relpartbound, c.oid),
             'FROM \\(''([0-9-]+)''\\) TO \\(''([0-9-]+)''\\)') AS b) x
         WHERE p.relnamespace = 'ledger'::regnamespace";
    let grown = world
        .db
        .ask(&format!("SELECT count(DISTINCT p.oid) {parts}"));
    assert!(grown.parse::<u32>().unwrap() >= 4, "{grown}");
    let other = world.db.ask(&format!(
        "SELECT coalesce(string_agg(c.relname, ' '), '') {parts}
         AND (b[1]::date = date_trunc('month', b[1]::date)::date
             AND b[2]::date = (b[1]::date + interval '1 month')::date) IS NOT TRUE"
    ));
    assert_eq!(other, "");
}
