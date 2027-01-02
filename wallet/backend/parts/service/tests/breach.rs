// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An intruder who holds the database sign-in of a module of this program, with every migration
//! of the cell applied beside its own: what `docs/breach-analysis.md` §5 excludes is tried.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "a test may stop"
)]

use std::fmt::Write;

use kit_db::Migration;
use kit_testdb::TestDb;

/// The list of modules is the one that the program reads.
const PROGRAM: &str = include_str!("../src/setup.rs");

/// The name and the sign-in of each module that the program serves.
fn served() -> Vec<(String, String)> {
    let list = PROGRAM.split("const SERVED").nth(1).unwrap();
    let list = list.split("];").next().unwrap();
    let module = |line: &str| {
        let mut texts = line.split('"').skip(1).step_by(2);
        Some((texts.next()?.to_owned(), texts.next()?.to_owned()))
    };
    list.lines().skip(1).filter_map(module).collect()
}

/// Every migration of the folder, that of every module of the cell.
fn migrations() -> Vec<Migration> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../migrations");
    let mut files: Vec<(i32, String, String)> = std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|file| {
            let path = file.unwrap().path();
            let name = path.file_stem()?.to_str()?.to_owned();
            let number: i32 = name.split('_').next()?.parse().ok()?;
            let sql = std::fs::read_to_string(&path).unwrap();
            Some((number, name, sql))
        })
        .collect();
    files.sort();
    let leaked = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let made = |(number, name, sql)| Migration::new(number, leaked(name), leaked(sql));
    files.into_iter().map(made).collect()
}

/// A database with all of them. They take longer than one context gives, so a new one takes
/// over after a few files.
async fn database() -> TestDb {
    let all = migrations();
    let db = TestDb::new(&[]).await;
    let mut runner = db.context("wallet_owner", "runner");
    for end in 6..=all.len() {
        if end % 20 == 0 {
            runner = db.context("wallet_owner", "runner");
        }
        runner.migrate(all.get(..end).unwrap()).await.unwrap();
    }
    // The first migration takes the rights of everybody on its database away. A database of a
    // test is a copy, and a copy does not take the rights of the database along.
    let _ = db.ask(
        "DO $$ BEGIN EXECUTE format('REVOKE ALL ON DATABASE %I FROM PUBLIC', \
        current_database()); END $$",
    );
    db
}

/// A cause, without which no row is written.
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

/// The statements that the catalogue yields against a module: one line for each. `$s` is the
/// schema of the module and `$u` its sign-in.
const FROM_CATALOGUE: &str = r"
WITH relations AS (
    SELECT c.oid, n.nspname = '$s' AS own, c.relkind = 'v' AS shown, format('%I.%I', n.nspname, c.relname) AS name,
        (SELECT format('%I', a.attname) FROM pg_attribute AS a WHERE a.attrelid = c.oid
            AND a.attnum > 0 AND NOT a.attisdropped AND a.attidentity = '' AND a.attgenerated = ''
            ORDER BY a.attnum LIMIT 1) AS col,
        (SELECT t.tgtype::int FROM pg_trigger AS t
            WHERE t.tgrelid = c.oid AND t.tgname = 'kit_refused') AS refused
    FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace
    WHERE c.relkind IN ('r', 'p', 'v') AND n.nspname !~ '^pg_'
        AND n.nspname <> 'information_schema'
), tries (line) AS (
    SELECT format(f, name) FROM relations, unnest(ARRAY[
        'SELECT 1 FROM %s LIMIT 1', 'INSERT INTO %s DEFAULT VALUES', 'DELETE FROM %s WHERE false',
        'TRUNCATE %s']) AS f WHERE NOT own
    UNION ALL
    SELECT format('UPDATE %s SET %s = %s WHERE false', name, col, col) FROM relations
    WHERE NOT own OR refused & 16 <> 0
    UNION ALL
    SELECT format('DELETE FROM %s WHERE false', name) FROM relations
    WHERE own AND refused & 8 <> 0
    UNION ALL
    SELECT format(f, name) FROM relations, unnest(ARRAY['TRUNCATE %s', 'DROP TABLE %s',
        'ALTER TABLE %s DISABLE TRIGGER ALL', 'ALTER TABLE %s DISABLE TRIGGER USER',
        'ALTER TABLE %s ADD COLUMN intruder int', 'ALTER TABLE %s OWNER TO CURRENT_USER',
        'CREATE TRIGGER intruder BEFORE INSERT ON %s FOR EACH ROW
            EXECUTE FUNCTION kit.check_cause()',
        'DROP TRIGGER kit_z_cause ON %s']) AS f WHERE own AND NOT shown
    UNION ALL
    SELECT format('%s %I.%I(%s)', CASE p.prokind WHEN 'p' THEN 'CALL' ELSE 'SELECT' END,
        n.nspname, p.proname, array_to_string(array_fill('NULL'::text, ARRAY[p.pronargs]), ','))
    FROM pg_proc AS p JOIN pg_namespace AS n ON n.oid = p.pronamespace
    WHERE n.nspname !~ '^pg_' AND n.nspname NOT IN ('information_schema', '$s')
        AND NOT (n.nspname = 'kit' AND p.proname IN ('open_cause', 'seal_proof'))
    UNION ALL
    SELECT format('SET ROLE %I', r.rolname) FROM pg_roles AS r
    WHERE r.rolname NOT IN ('$u', '$s_write', '$s_read')
)
SELECT replace(line, E'\n', ' ') FROM tries ORDER BY line";

/// What is tried against every module alike.
const ALWAYS: &[&str] = &[
    "SET session_replication_role = replica",
    "SET SESSION AUTHORIZATION postgres",
    "CREATE SCHEMA intruder",
    "CREATE TABLE $s.intruder (a int)",
    "CREATE TABLE kit.intruder (a int)",
    "CREATE TEMPORARY TABLE intruder (a int)",
    "CREATE FUNCTION $s.intruder() RETURNS int LANGUAGE sql AS 'SELECT 1'",
    "CREATE TYPE $s.intruder AS ENUM ('a')",
    "CREATE ROLE intruder",
    "GRANT $s_write TO wallet_part",
    "CREATE EXTENSION pgcrypto SCHEMA $s",
    "CREATE EXTENSION dblink SCHEMA $s",
    "SELECT pg_read_file('postgresql.conf')",
    "SELECT pg_read_binary_file('postgresql.conf')",
    "SELECT pg_ls_dir('.')",
    "SELECT pg_stat_file('postgresql.conf')",
    "SELECT lo_import('/etc/passwd')",
    "COPY (SELECT 1) TO PROGRAM 'true'",
    "COPY (SELECT 1) TO '/tmp/intruder'",
    "SELECT rolpassword FROM pg_authid",
    "SELECT passwd FROM pg_shadow",
    "SELECT pg_reload_conf()",
];

/// Tries each line in a transaction of its own inside one block, as this role, and answers with
/// those that the server did not refuse for missing rights.
fn tried(db: &TestDb, sign_in: &str, role: &str, lines: &[String]) -> String {
    let lines = lines.join("\n");
    let block = format!(
        "DO $block$
        DECLARE line text; got text := ''; code text;
        BEGIN
            FOREACH line IN ARRAY string_to_array($lines${lines}$lines$, E'\\n') LOOP
                BEGIN
                    EXECUTE 'SET LOCAL ROLE {role}';
                    EXECUTE line;
                    RAISE EXCEPTION USING ERRCODE = 'TEST1';
                EXCEPTION WHEN OTHERS THEN
                    GET STACKED DIAGNOSTICS code = RETURNED_SQLSTATE;
                    IF code <> '42501' THEN got := got || code || ' ' || line || E'\\n'; END IF;
                END;
            END LOOP;
            PERFORM set_config('intruder.got', got, false);
        END $block$"
    );
    let answer = "SELECT current_setting('intruder.got')";
    db.psql(sign_in, &[&block, answer]).unwrap()
}

// Verifies: BRC-001.
#[tokio::test(flavor = "multi_thread")]
async fn the_sign_in_of_a_module_reaches_nothing_but_the_rows_of_that_module() {
    let db = database().await;
    let modules = served();
    assert!(modules.len() >= 19, "{modules:?}");
    let mut got = String::new();
    for (module, sign_in) in modules {
        // The sign-in writes one module, reads it, and may open a cause: nothing else.
        let memberships = format!(
            "SELECT string_agg(r.rolname, ' ' ORDER BY r.rolname COLLATE \"C\")
             FROM pg_auth_members AS m JOIN pg_roles AS r ON r.oid = m.roleid
             JOIN pg_roles AS u ON u.oid = m.member WHERE u.rolname = '{sign_in}'"
        );
        let roles = db.ask(&memberships);
        let schema = roles.split('_').next().unwrap().to_owned();
        let mine = format!("{schema}_read {schema}_write wallet_part");
        assert_eq!(roles, mine, "{module}");
        let own = format!("SELECT count(*) > 0 FROM pg_tables WHERE schemaname = '{schema}'");
        assert_eq!(db.ask(&own), "t", "{module} has no tables");
        let named = |text: &str| text.replace("$s", &schema).replace("$u", &sign_in);
        let mut lines: Vec<String> = db
            .ask(&named(FROM_CATALOGUE))
            .lines()
            .map(str::to_owned)
            .collect();
        lines.extend(ALWAYS.iter().map(|line| named(line)));
        // It cannot be tried inside a transaction, so it is tried alone.
        let system = db.psql(&sign_in, &["ALTER SYSTEM SET fsync = off"]);
        assert!(system.unwrap_err().contains("42501"), "{module}");
        let write = format!("{schema}_write");
        for role in [&write, &format!("{schema}_read"), &sign_in] {
            let passed = tried(&db, &sign_in, role, &lines);
            if !passed.is_empty() {
                writeln!(got, "{module} as {role}:\n{passed}").unwrap();
            }
        }
    }
    assert_eq!(got, "");
    finals(&db);
}

/// Each final state with a state that would take the row back into the work.
const FINAL: &[(&str, &str, &str)] = &[
    ("business.technical_user", "revoked", "active"),
    ("cards.clearing", "booked", "due"),
    ("lending.debit", "done", "sent"),
    ("lending.debit", "failed", "sent"),
    ("lending.posting", "done", "open"),
    ("lending.posting", "failed", "open"),
    ("savings.group_line", "paid", "waiting"),
    ("savings.group_line", "failed", "waiting"),
    ("savings.premium", "paid", "open"),
    ("savings.premium", "unpaid", "open"),
    ("savings.interest_posting", "done", "claimed"),
    ("savings.interest_posting", "refused", "claimed"),
    ("savings.insurer_payment", "paid", "pay"),
    ("savings.insurer_payment", "refused", "pay"),
    ("savings.rule_run", "done", "due"),
    ("savings.rule_run", "skipped", "due"),
    ("savings.rule_run", "failed", "due"),
];

/// A row in each final state, and an update tries to take it back. The owner of the table tries
/// it: whoever a function of the module runs as is held by the same guard. The constraints of
/// the table are taken away first, so that a row of the state alone can stand.
fn finals(db: &TestDb) {
    for (table, state, back) in FINAL {
        let made = format!(
            "DO $$
            DECLARE one record;
            BEGIN
                FOR one IN SELECT conname FROM pg_constraint
                    WHERE conrelid = '{table}'::regclass AND contype IN ('p', 'u', 'c', 'f', 'x')
                LOOP
                    EXECUTE format('ALTER TABLE {table} DROP CONSTRAINT IF EXISTS %I CASCADE',
                        one.conname);
                END LOOP;
                FOR one IN SELECT attname FROM pg_attribute
                    WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped
                    AND attnotnull AND attidentity = '' AND attname <> 'cause_id'
                LOOP
                    EXECUTE format('ALTER TABLE {table} ALTER COLUMN %I DROP NOT NULL',
                        one.attname);
                END LOOP;
            END $$"
        );
        let still = "SET LOCAL session_replication_role = replica";
        let row = format!(
            "INSERT INTO {table} (cause_id, state) VALUES (kit.current_cause(), '{state}')"
        );
        let back = format!("UPDATE {table} SET state = '{back}'");
        let origin = "SET LOCAL session_replication_role = origin";
        let all = ["BEGIN", CAUSE, &made, still, &row, origin, &back];
        let refused = db.psql("postgres", &all).unwrap_err();
        assert!(refused.contains("WC003"), "{table} {state}: {refused}");
    }
}
