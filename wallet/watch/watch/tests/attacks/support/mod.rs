// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A server in a container that ends with the process, a database that plays the cell, the
//! database of the watch, test keys and a folder as archive.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use proofs::{Algorithm, CellId, Env, Key, Keys, Kind, Text};
use tokio::sync::OnceCell;
use tokio_postgres::{Client, NoTls};
use wallet_tap::Tap;
use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Archive, Fault, Folder};
use wallet_watch::{Keyring, MIGRATIONS, Outside, PartKeys, Settings, StaffKeys, Unseal, Watch};

pub(crate) const CELL: &str = "cel_01jv0000000000000000000000";

pub(crate) fn w<T: proofs::Word>(text: &str) -> T {
    T::read(text).ok().unwrap()
}

pub(crate) struct TestKey {
    kid: Text,
    pair: Ed25519KeyPair,
}

impl TestKey {
    pub(crate) fn new(kid: &str, seed: u8) -> Self {
        Self {
            kid: w(kid),
            pair: Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap(),
        }
    }

    pub(crate) fn keys<T: Kind>(&self, stamp: &Stamp) -> Keys {
        let public = self.pair.public_key().as_ref();
        let key = Key::new::<T>(
            self.kid.clone(),
            Algorithm::EdDsa,
            stamp.issuer.clone(),
            stamp.cell.clone(),
            stamp.env,
            public,
        );
        Keys::new(vec![key.unwrap()]).unwrap()
    }
}

impl Signer for TestKey {
    fn kid(&self) -> &Text {
        &self.kid
    }
    fn algorithm(&self) -> Algorithm {
        Algorithm::EdDsa
    }
    fn sign(&self, bytes: &[u8]) -> Result<Vec<u8>, Fault> {
        Ok(self.pair.sign(bytes).as_ref().to_vec())
    }
}

/// Stands for the proof key: what is sealed cannot be read in the database or the archive.
pub(crate) struct TestSeal;

pub(crate) fn seal(plain: &[u8]) -> Vec<u8> {
    plain.iter().map(|b| b ^ 0x5a).collect()
}

impl Unseal for TestSeal {
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, Fault> {
        Ok(seal(sealed))
    }
}

pub(crate) fn stamp(part: &str) -> Stamp {
    let cell: CellId = w(CELL);
    Stamp {
        issuer: w(&format!("spiffe://{CELL}.live/{part}")),
        audience: w(&format!("spiffe://{CELL}.live/guard")),
        cell,
        env: w::<Env>("live"),
    }
}

/// Stands for the security keys of staff and parts: the signature is the name and the content.
pub(crate) struct Signed;

pub(crate) fn signature(who: &str, content: &[u8]) -> Vec<u8> {
    [who.as_bytes(), content].concat()
}

impl StaffKeys for Signed {
    fn signed(&self, staff: &str, content: &[u8], given: &[u8]) -> bool {
        given == signature(staff, content)
    }
}

impl PartKeys for Signed {
    fn signed(&self, part: &str, instance: &str, content: &[u8], given: &[u8]) -> bool {
        given == signature(&format!("{part}/{instance}"), content)
    }
}

pub(crate) fn pin_stamp() -> Stamp {
    Stamp {
        audience: w(&format!("spiffe://{CELL}.live/identity")),
        ..stamp("pin")
    }
}

static PORT: OnceCell<u16> = OnceCell::const_new();
static NEXT: AtomicU32 = AtomicU32::new(0);

fn docker(arguments: &[&str]) -> String {
    let output = Command::new("docker").args(arguments).output().unwrap();
    assert!(
        output.status.success(),
        "docker {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

async fn try_connect(port: u16, user: &str, database: &str) -> Option<Client> {
    let mut config = tokio_postgres::Config::new();
    config
        .host("127.0.0.1")
        .port(port)
        .user(user)
        .dbname(database);
    let (client, connection) = config.connect(NoTls).await.ok()?;
    tokio::spawn(connection);
    Some(client)
}

pub(crate) async fn connect(port: u16, user: &str, database: &str) -> Client {
    try_connect(port, user, database).await.unwrap()
}

async fn start() -> u16 {
    let name = format!("wallet-w1-10-{}", std::process::id());
    docker(&[
        "run",
        "-d",
        "--name",
        &name,
        "-e",
        "POSTGRES_HOST_AUTH_METHOD=trust",
        "-p",
        "127.0.0.1::5432",
        "--tmpfs",
        "/var/lib/postgresql",
        "postgres:18-alpine",
        "-c",
        "fsync=off",
        "-c",
        "wal_level=logical",
        "-c",
        "max_replication_slots=64",
        "-c",
        "max_connections=300",
    ]);
    let script = format!(
        "while kill -0 {} 2>/dev/null; do sleep 1; done; docker rm -f {name}",
        std::process::id()
    );
    #[expect(clippy::zombie_processes, reason = "it ends after this process")]
    Command::new("setsid")
        .args(["sh", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let port = docker(&["port", &name, "5432/tcp"]);
    let port: u16 = port
        .lines()
        .next()
        .unwrap()
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    for _ in 0..600 {
        if let Some(server) = try_connect(port, "postgres", "postgres").await {
            server
                .batch_execute(
                    "CREATE ROLE wallet_watch LOGIN; CREATE ROLE wallet_tap LOGIN REPLICATION",
                )
                .await
                .unwrap();
            return port;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("no database");
}

/// The tables of the cell, with the columns that the watch reads.
const CELL_TABLES: &str = "
CREATE SCHEMA kit; CREATE SCHEMA ledger; CREATE SCHEMA movement; CREATE SCHEMA wallet; CREATE SCHEMA staff;
CREATE TABLE staff.change (id uuid PRIMARY KEY, class text, content text, complete text,
    prepared_by text, cause_id uuid);
CREATE TABLE kit.causes (id uuid PRIMARY KEY, part text NOT NULL);
CREATE TABLE kit.changes (cause_id uuid, seq bigserial PRIMARY KEY, relation text,
    added bigint, changed bigint, removed bigint);
CREATE TABLE kit.sealed_proofs (movement_id uuid PRIMARY KEY, sealed bytea, cause_id uuid);
CREATE TABLE ledger.account (id uuid PRIMARY KEY, owner_ref text, currency text, cause_id uuid);
CREATE TABLE ledger.journal (id uuid PRIMARY KEY, movement_id uuid, reverses uuid, cause_id uuid);
CREATE TABLE ledger.line (journal_id uuid, line_no int, account_id uuid, side text, amount bigint,
    currency text, account_seq bigint, cause_id uuid, PRIMARY KEY (journal_id, line_no));
CREATE TABLE movement.movement (id uuid PRIMARY KEY, movement_type text, party text, source uuid,
    destination uuid, destination_party text, currency text, amount bigint, total bigint,
    created_ms bigint, cause_id uuid);
CREATE TABLE wallet.wallet (id uuid PRIMARY KEY, number text, account_id uuid, cause_id uuid);
CREATE TABLE ledger.hold (id uuid PRIMARY KEY, account_id uuid, amount bigint, captured bigint,
    released bigint, movement_id uuid, cause_id uuid);
-- The count of rows for each cause, as the database of the cell keeps it.
CREATE FUNCTION kit.count_rows() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE n bigint; BEGIN
    SELECT count(*) INTO n FROM touched;
    IF n > 0 AND coalesce(current_setting('test.cause', true), '') <> '' THEN
        INSERT INTO kit.changes (cause_id, relation, added, changed, removed)
        VALUES (current_setting('test.cause')::uuid, TG_TABLE_SCHEMA || '.' || TG_TABLE_NAME,
            CASE WHEN TG_OP = 'INSERT' THEN n ELSE 0 END, CASE WHEN TG_OP = 'UPDATE' THEN n ELSE 0 END, 0);
    END IF;
    RETURN NULL;
END $$;
DO $$ DECLARE t text; BEGIN
    FOREACH t IN ARRAY ARRAY['kit.sealed_proofs', 'ledger.account', 'ledger.journal', 'ledger.line',
        'ledger.hold', 'movement.movement', 'wallet.wallet', 'staff.change'] LOOP
        EXECUTE format('CREATE TRIGGER added AFTER INSERT ON %s REFERENCING NEW TABLE AS touched
            FOR EACH STATEMENT EXECUTE FUNCTION kit.count_rows()', t);
        EXECUTE format('CREATE TRIGGER changed AFTER UPDATE ON %s REFERENCING NEW TABLE AS touched
            FOR EACH STATEMENT EXECUTE FUNCTION kit.count_rows()', t);
    END LOOP;
END $$;
CREATE PUBLICATION watch FOR ALL TABLES;";

/// A folder that plays a store with a lock for the given time.
pub(crate) struct Locked(pub(crate) Folder, pub(crate) u64);

impl Archive for Locked {
    fn put(&self, stream: &str, n: u64, bytes: &[u8]) -> Result<(), Fault> {
        self.0.put(stream, n, bytes)
    }
    fn get(&self, stream: &str, n: u64) -> Result<Option<Vec<u8>>, Fault> {
        self.0.get(stream, n)
    }
    fn keeps_ms(&self) -> Result<u64, Fault> {
        Ok(self.1)
    }
}

pub(crate) type TestWatch = Watch<Locked, TestKey, TestSeal>;

pub(crate) struct World {
    pub(crate) port: u16,
    pub(crate) database: String,
    pub(crate) cell: Client,
    /// The database of the watch as its owner.
    pub(crate) owner: Client,
    pub(crate) watch: TestWatch,
    pub(crate) folder: PathBuf,
    pub(crate) tap: Client,
    next: AtomicU32,
}

pub(crate) fn uuid(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

impl World {
    pub(crate) async fn new(settings: Settings) -> Self {
        Self::with_lock(settings, u64::MAX).await
    }

    /// A world whose archive holds what it takes for `lock` ms.
    pub(crate) async fn with_lock(settings: Settings, lock: u64) -> Self {
        let port = *PORT.get_or_init(start).await;
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let (database, books) = (format!("cell{n}"), format!("books{n}"));
        let server = connect(port, "postgres", "postgres").await;
        for name in [&database, &books] {
            server
                .batch_execute(&format!("CREATE DATABASE {name}"))
                .await
                .unwrap();
        }
        let cell = connect(port, "postgres", &database).await;
        cell.batch_execute(CELL_TABLES).await.unwrap();
        cell.batch_execute(&format!(
            "SELECT pg_create_logical_replication_slot('slot{n}', 'pgoutput')"
        ))
        .await
        .unwrap();
        let owner = connect(port, "postgres", &books).await;
        for sql in MIGRATIONS {
            owner.batch_execute(sql).await.unwrap();
        }
        owner
            .batch_execute(
                "INSERT INTO watch.may_change SELECT 'engine', t FROM unnest(ARRAY['ledger.account', 'ledger.journal',
                 'ledger.line', 'movement.movement', 'wallet.wallet', 'kit.sealed_proofs', 'ledger.hold',
                 'staff.change']) t;
                 INSERT INTO watch.release_shown VALUES ('rel-1', 'en');
                 UPDATE watch.setting SET value = 1000 WHERE name = 'inbound_single';
                 UPDATE watch.setting SET value = 1500 WHERE name = 'inbound_open'",
            )
            .await
            .unwrap();
        owner
            .execute("INSERT INTO watch.source VALUES ($1)", &[&database])
            .await
            .unwrap();
        let folder = std::env::temp_dir().join(format!("watch-{}-{n}", std::process::id()));
        let connector = TestKey::new("connector", 3);
        let connectors = stamp("connector");
        let outside = Outside {
            archive: Locked(Folder(folder.clone()), lock),
            signer: TestKey::new("watch", 1),
            unseal: TestSeal,
            stamp: stamp("watch"),
            keys: Keyring {
                cell: w(CELL),
                connectors: (
                    connectors.clone(),
                    connector.keys::<proofs::Connector>(&connectors),
                ),
                delivery: (
                    stamp("delivery"),
                    TestKey::new("delivery", 8).keys::<proofs::Connector>(&stamp("delivery")),
                ),
                pins: (
                    pin_stamp(),
                    TestKey::new("pin", 4).keys::<proofs::PinProof>(&pin_stamp()),
                ),
                engine: (
                    stamp("engine"),
                    TestKey::new("engine", 5).keys::<proofs::Instruction>(&stamp("engine")),
                ),
                guard: (
                    stamp("guard"),
                    TestKey::new("guard", 6).keys::<proofs::Permit>(&stamp("guard")),
                ),
                staff: Arc::new(Signed),
            },
        };
        let watch = Watch::new(
            connect(port, "wallet_watch", &books).await,
            outside,
            settings,
        );
        let tap = connect(port, "wallet_tap", &database).await;
        Self {
            port,
            database,
            cell,
            owner,
            watch,
            folder,
            tap,
            next: AtomicU32::new(1),
        }
    }

    /// Runs the tap until it has sent everything.
    pub(crate) async fn run_tap(&self) -> Result<usize, Fault> {
        let slot = self.database.replace("cell", "slot");
        let tap = Tap {
            client: &self.tap,
            database: &self.database,
            slot: &slot,
            publication: "watch",
        };
        tap.run(&self.watch, 10_000).await
    }

    /// One transaction of the cell by `part`; `{c}` in a statement is its cause.
    pub(crate) async fn cell_tx(&self, part: &str, statements: &[String]) {
        let cause = uuid(900_000 + self.next.fetch_add(1, Ordering::SeqCst));
        let mut sql = format!(
            "BEGIN; SET LOCAL test.cause = '{cause}'; INSERT INTO kit.causes VALUES ('{cause}', '{part}');"
        );
        for one in statements {
            sql.push_str(&one.replace("{c}", &format!("'{cause}'")));
            sql.push(';');
        }
        sql.push_str("COMMIT");
        self.cell.batch_execute(&sql).await.unwrap();
    }

    pub(crate) async fn text(&self, sql: &str) -> String {
        let sql = format!(
            "SELECT coalesce(string_agg(x::text, ',' ORDER BY x::text), '') FROM ({sql}) t(x)"
        );
        self.owner.query_one(&sql, &[]).await.unwrap().get(0)
    }
}

impl wallet_receiver::LiftKeys for Signed {
    fn signed(&self, staff: &str, content: &[u8], given: &[u8]) -> bool {
        given == signature(staff, content)
    }
}
