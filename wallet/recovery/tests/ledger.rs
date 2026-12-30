// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The replay into the real migrations of the ledger, written as the role of the ledger. The
//! measurement of RCV-007 runs on request: `cargo test --release --test ledger -- --ignored
//! --nocapture`.

#![allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    clippy::missing_panics_doc,
    clippy::unused_async_trait_impl,
    clippy::unused_self,
    clippy::format_collect,
    clippy::needless_pass_by_value,
    clippy::print_stderr,
    reason = "tests may stop, measure and tell"
)]

#[allow(dead_code, reason = "only a part of the old cell is used here")]
#[path = "support/cell.rs"]
mod cell;
#[allow(dead_code, reason = "only a part of the new cell is used here")]
#[path = "support/newcell.rs"]
mod newcell;
#[allow(dead_code, reason = "only a part is used here")]
mod support;

use cell::{DATABASE, Memory, Old, Phone, keyring, public, salary};
use newcell::World;
use support::{CELL, connect, database, uuid};
use tokio::sync::Mutex;
use tokio_postgres::Client;
use wallet_recovery::books::Account;
use wallet_recovery::changes::Profile;
use wallet_recovery::ports::{Engine, Restored};
use wallet_recovery::replay::{Rebuild, Summary};
use wallet_recovery::{Fault, MIGRATIONS};

macro_rules! sql {
    ($name:literal) => {
        include_str!(concat!("../../backend/migrations/", $name, ".sql"))
    };
}

const LEDGER: [&str; 15] = [
    sql!("0001_kit"),
    sql!("0002_requests"),
    sql!("0003_events"),
    sql!("0004_jobs"),
    sql!("0005_proofs"),
    sql!("0010_ledger_accounts"),
    sql!("0011_ledger_journals"),
    sql!("0012_ledger_holds"),
    sql!("0013_ledger_posting"),
    sql!("0014_ledger_busy"),
    sql!("0015_ledger_proofs"),
    sql!("0016_ledger_days"),
    sql!("0017_ledger_requests"),
    sql!("0018_ledger_keeping"),
    sql!("0019_ledger_storage"),
];

/// The cause that the kit writes for every transaction.
const CAUSE: &str = "INSERT INTO kit.causes (instance, build, op, trace, request, principal) VALUES \
    ('t-1', decode(repeat('09', 32), 'hex'), 'recovery.Replay', decode(repeat('07', 16), 'hex'), \
    decode(repeat('08', 32), 'hex'), 'recovery')";

/// The cause and then the role of the module.
fn as_ledger() -> String {
    format!("{CAUSE}; SET LOCAL ROLE ledger_write")
}

/// The ledger of a new cell. Reference, state and time, which belong to the movement module,
/// stand in a table of the test.
struct Ledger(Mutex<Client>);

fn db(e: tokio_postgres::Error) -> Fault {
    eprintln!("{:?}", e.as_db_error());
    Fault::Database
}

impl Ledger {
    async fn new() -> Self {
        let server = connect("postgres", "postgres").await;
        let bootstrap = sql!("bootstrap");
        server.batch_execute(bootstrap).await.unwrap();
        let name = database(&[]).await;
        let own = format!("ALTER DATABASE {name} OWNER TO wallet_owner");
        server.batch_execute(&own).await.unwrap();
        let owner = connect("wallet_owner", &name).await;
        // As the kit's runner does it: each migration has its cause, the first one makes them.
        for (n, script) in LEDGER.iter().enumerate() {
            let cause = if n == 0 { "SELECT 1" } else { CAUSE };
            let step = format!("BEGIN; {cause};\n{script};\nCOMMIT");
            owner.batch_execute(&step).await.unwrap();
        }
        let client = connect("postgres", &name).await;
        client
            .batch_execute(
                "CREATE SCHEMA part; GRANT USAGE ON SCHEMA part TO ledger_write; \
                 CREATE TABLE part.restored (movement uuid PRIMARY KEY, reference text NOT NULL, \
                 state text NOT NULL, created_ms bigint NOT NULL); \
                 GRANT SELECT, INSERT ON part.restored TO ledger_write",
            )
            .await
            .unwrap();
        let day = format!(
            "BEGIN; {}; SELECT ledger.turn_day('2026-12-25'); COMMIT",
            as_ledger()
        );
        client.batch_execute(&day).await.unwrap();
        Self(Mutex::new(client))
    }

    async fn ask(&self, sql: &str) -> String {
        let client = self.0.lock().await;
        let sql = format!("SELECT coalesce(({sql})::text, '')");
        client.query_one(&sql, &[]).await.unwrap().get(0)
    }
}

impl Engine for Ledger {
    async fn restore(&self, _: &[Profile]) -> Result<(), Fault> {
        Ok(())
    }

    async fn open(&self, accounts: &[Account]) -> Result<(), Fault> {
        let mut client = self.0.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        tx.batch_execute(&as_ledger()).await.map_err(db)?;
        let ids: Vec<&str> = accounts.iter().map(|a| a.id.as_str()).collect();
        let owners: Vec<Option<&str>> = accounts.iter().map(|a| a.owner.as_deref()).collect();
        let currencies: Vec<&str> = accounts.iter().map(|a| a.currency.as_str()).collect();
        let sql = "SELECT ledger.open_account(a.id::uuid, 'replay/' || a.id, \
                   CASE WHEN a.owner IS NULL THEN 'asset' ELSE 'liability' END, \
                   CASE WHEN a.owner IS NULL THEN 'debit' ELSE 'credit' END, a.currency, a.owner, \
                   CASE WHEN a.owner IS NULL THEN 'unbounded' ELSE 'no_overdraft' END, NULL, false) \
                   FROM unnest($1::text[], $2::text[], $3::text[]) AS a (id, owner, currency)";
        tx.query(sql, &[&ids, &owners, &currencies])
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    async fn apply(&self, batch: &[Restored]) -> Result<Vec<bool>, Fault> {
        let mut client = self.0.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        tx.batch_execute(&as_ledger()).await.map_err(db)?;
        let (mut of, mut account, mut side, mut amount) = (vec![], vec![], vec![], vec![]);
        for (n, m) in (1_i32..).zip(batch) {
            for line in &m.lines {
                of.push(n);
                account.push(line.account.as_str());
                side.push(if line.debit { "debit" } else { "credit" });
                amount.push(i64::try_from(line.amount).map_err(|_| Fault::Form)?);
            }
        }
        let journals: Vec<&str> = batch.iter().map(|m| m.journal.as_str()).collect();
        let keys: Vec<&str> = batch.iter().map(|m| m.key.as_str()).collect();
        let movements: Vec<&str> = batch.iter().map(|m| m.movement.as_str()).collect();
        let currencies: Vec<&str> = batch.iter().map(|m| m.currency.as_str()).collect();
        let lock = "SELECT count(*) FROM ledger.lock_accounts($1::text[]::uuid[])";
        tx.query_one(lock, &[&account]).await.map_err(db)?;
        let post = "WITH g AS (SELECT j, array_agg(a::uuid ORDER BY o) AS accounts, \
              array_agg(s ORDER BY o) AS sides, array_agg(v ORDER BY o) AS amounts \
              FROM unnest($1::int[], $2::text[], $3::text[], $4::bigint[]) WITH ORDINALITY \
              AS l (j, a, s, v, o) GROUP BY j) \
            SELECT p.r_outcome FROM (SELECT * FROM unnest($5::text[], $6::text[], $7::text[], \
              $8::text[]) WITH ORDINALITY AS m (journal, key, movement, currency, j) \
              JOIN g USING (j) ORDER BY j OFFSET 0) AS q \
            CROSS JOIN LATERAL ledger.post(q.journal::uuid, ARRAY[q.key, 'replay:1', 'posting'], \
              q.movement::uuid, NULL, NULL, NULL, 31, 1000, q.accounts, q.sides, q.amounts, \
              array_fill(q.currency, ARRAY[cardinality(q.accounts)]), '{}', '{}', '{}', '{}') AS p";
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 8] = [
            &of,
            &account,
            &side,
            &amount,
            &journals,
            &keys,
            &movements,
            &currencies,
        ];
        let rows = tx.query(post, &values).await.map_err(db)?;
        let mut held = Vec::new();
        for row in &rows {
            match row.get::<_, &str>(0) {
                "DONE" | "SAME" => held.push(true),
                "KEY_REUSED" => return Err(Fault::Differs),
                _ => held.push(false),
            }
        }
        let references: Vec<&str> = batch.iter().map(|m| m.reference.as_str()).collect();
        let states: Vec<&str> = batch.iter().map(|m| m.state.as_str()).collect();
        let times: Vec<i64> = batch.iter().map(|m| m.created_ms.cast_signed()).collect();
        let note = "INSERT INTO part.restored SELECT m::uuid, r, s, t \
                    FROM unnest($1::text[], $2::text[], $3::text[], $4::bigint[], $5::bool[]) \
                    AS x (m, r, s, t, held) WHERE held ON CONFLICT DO NOTHING";
        tx.execute(note, &[&movements, &references, &states, &times, &held])
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(held)
    }

    async fn held(&self) -> Result<Vec<String>, Fault> {
        let client = self.0.lock().await;
        let sql = "SELECT source_key FROM ledger.journal_key";
        let rows = client.query(sql, &[]).await.map_err(db)?;
        Ok(rows.iter().map(|r| r.get(0)).collect())
    }

    async fn balances(&self) -> Result<Vec<Account>, Fault> {
        let client = self.0.lock().await;
        let sql = "SELECT a.id::text, a.owner_ref, a.currency, coalesce(sum(CASE l.side \
                   WHEN 'credit' THEN l.amount WHEN 'debit' THEN -l.amount END), 0)::bigint \
                   FROM ledger.account a LEFT JOIN ledger.line l ON l.account_id = a.id \
                   GROUP BY a.id";
        let rows = client.query(sql, &[]).await.map_err(db)?;
        let account = |r: &tokio_postgres::Row| Account {
            id: r.get(0),
            owner: r.get(1),
            currency: r.get(2),
            balance: r.get(3),
        };
        Ok(rows.iter().map(account).collect())
    }
}

/// An old cell with a funded payer and `payments` genuine payments of one minor unit.
fn history(phone: &Phone, world: &World, payments: u32) -> (Old<Memory>, u64) {
    let mut old = Old::new(Memory::default());
    salary(&mut old, world);
    for n in 2..2 + payments {
        old.tx(&phone.pays(n, 1));
    }
    let last = old.seal(CELL);
    (old, last)
}

async fn replay(
    old: &Old<Memory>,
    last: u64,
    phone: &Phone,
    world: &World,
    engine: &impl Engine,
) -> Summary {
    let name = database(MIGRATIONS).await;
    let mut state = connect("wallet_recovery", &name).await;
    let (keys, public, databases) = (keyring(phone), public(CELL), [DATABASE.to_owned()]);
    let rebuild = Rebuild {
        archive: &old.archive,
        public: &public,
        last_root: last,
        databases: &databases,
        new_cell: "cel_01jv0000000000000000000009",
        engine,
        outside: world,
        keys: &keys,
        exits: &[],
        loss_accounts: &[],
        tracked: &[],
    };
    rebuild.replay(&mut state).await.unwrap()
}

// Verifies: RCV-005.
#[tokio::test]
async fn the_real_ledger_holds_each_movement_once_with_its_old_ids() {
    let (phone, world) = (Phone::new(), World::default());
    let engine = Ledger::new().await;
    let (old, last) = history(&phone, &world, 3);
    let summary = replay(&old, last, &phone, &world, &engine).await;
    assert_eq!(summary.applied, 4, "{:?}", summary.open);
    let journals = "SELECT count(*) FROM ledger.journal";
    assert_eq!(engine.ask(journals).await, "4");
    let kept = "SELECT concat_ws(' ', j.id, j.movement_id, r.reference, r.state, r.created_ms) \
                FROM ledger.journal j JOIN part.restored r ON r.movement = j.movement_id \
                WHERE r.reference = 'REF2'";
    let expected = format!(
        "{} {} REF2 pending 1002",
        uuid(200_002),
        cell::movement_id(2)
    );
    assert_eq!(engine.ask(kept).await, expected);
    // The same batch again changes nothing; other content under its key is refused.
    let mut again = Restored {
        key: format!("movement/{}", cell::movement_id(2)),
        movement: cell::movement_id(2),
        journal: uuid(200_002),
        reference: "REF2".into(),
        state: "pending".into(),
        kind: "p2p_transfer".into(),
        party: cell::PAYER.into(),
        created_ms: 1002,
        currency: "ETB".into(),
        lines: Vec::new(),
    };
    for (account, debit) in [(cell::A, true), (cell::B, false)] {
        again.lines.push(wallet_recovery::ports::Posting {
            account: uuid(account),
            debit,
            amount: 1,
        });
    }
    let one = [again.clone()];
    assert_eq!(engine.apply(&one).await, Ok(vec![true]));
    assert_eq!(engine.ask(journals).await, "4");
    again.lines[0].amount = 2;
    again.lines[1].amount = 2;
    assert_eq!(engine.apply(&[again]).await, Err(Fault::Differs));
}

// Verifies: RCV-007.
#[tokio::test]
#[ignore = "a measurement, run on request"]
async fn measure_the_replay_rate() {
    let (phone, world) = (Phone::new(), World::default());
    let engine = Ledger::new().await;
    let (old, last) = history(&phone, &world, 20_000);
    let start = std::time::Instant::now();
    let summary = replay(&old, last, &phone, &world, &engine).await;
    let taken = start.elapsed().as_millis();
    assert_eq!(summary.applied, 20_001);
    let rate = u128::from(summary.applied) * 1000 / taken.max(1);
    eprintln!(
        "{} movements in {taken} ms: {rate} a second",
        summary.applied
    );
}

/// An engine that takes everything, so that what is left is the replay itself.
struct Sink;

impl Engine for Sink {
    async fn restore(&self, _: &[Profile]) -> Result<(), Fault> {
        Ok(())
    }

    async fn open(&self, _: &[Account]) -> Result<(), Fault> {
        Ok(())
    }
    async fn apply(&self, batch: &[Restored]) -> Result<Vec<bool>, Fault> {
        Ok(vec![true; batch.len()])
    }
    async fn held(&self) -> Result<Vec<String>, Fault> {
        Ok(Vec::new())
    }
    async fn balances(&self) -> Result<Vec<Account>, Fault> {
        Ok(Vec::new())
    }
}

// Verifies: RCV-007.
#[tokio::test]
#[ignore = "a measurement, run on request"]
async fn measure_the_replay_without_an_engine() {
    let (phone, world) = (Phone::new(), World::default());
    let (old, last) = history(&phone, &world, 20_000);
    let start = std::time::Instant::now();
    let summary = replay(&old, last, &phone, &world, &Sink).await;
    let taken = start.elapsed().as_millis();
    let rate = u128::from(summary.applied) * 1000 / taken.max(1);
    eprintln!(
        "without an engine: {} movements in {taken} ms: {rate} a second",
        summary.applied
    );
}
