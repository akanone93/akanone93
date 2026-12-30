// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One server in a container that ends with the process, a database for each test, test keys.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use proofs::{Algorithm, Text, Word};
use tokio::sync::OnceCell;
use tokio_postgres::{Client, NoTls};
use wallet_verify::Fault;
use wallet_verify::roots::Signer;

pub(crate) const CELL: &str = "cel_01jv0000000000000000000000";

pub(crate) fn w<T: Word>(text: &str) -> T {
    T::read(text).ok().unwrap()
}

pub(crate) fn uuid(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

pub(crate) struct TestKey {
    kid: Text,
    pub(crate) pair: Ed25519KeyPair,
}

impl TestKey {
    pub(crate) fn new(kid: &str, seed: u8) -> Self {
        Self {
            kid: w(kid),
            pair: Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap(),
        }
    }

    pub(crate) fn public(&self) -> &[u8] {
        self.pair.public_key().as_ref()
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

/// A folder of its own for one test.
pub(crate) fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("recovery-{}-{name}", std::process::id()));
    drop(std::fs::remove_dir_all(&path));
    std::fs::create_dir_all(&path).unwrap();
    path
}

static PORT: OnceCell<u16> = OnceCell::const_new();
static NEXT: AtomicU32 = AtomicU32::new(0);

fn docker(arguments: &[&str]) -> String {
    let output = Command::new("docker").args(arguments).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "docker {arguments:?}: {said}");
    String::from_utf8(output.stdout).unwrap()
}

async fn try_connect(port: u16, user: &str, database: &str) -> Option<Client> {
    let mut config = tokio_postgres::Config::new();
    config.host("127.0.0.1").port(port);
    config.user(user).dbname(database);
    let (client, connection) = config.connect(NoTls).await.ok()?;
    // Its own thread: the tests have one run time each, and connections outlive none of them.
    tokio::spawn(connection);
    Some(client)
}

pub(crate) async fn connect(user: &str, database: &str) -> Client {
    let port = *PORT.get_or_init(start).await;
    try_connect(port, user, database).await.unwrap()
}

async fn start() -> u16 {
    let name = format!("wallet-w4-07-{}", std::process::id());
    let mut run = vec!["run", "-d", "--name", &name];
    run.extend([
        "-e",
        "POSTGRES_HOST_AUTH_METHOD=trust",
        "-p",
        "127.0.0.1::5432",
    ]);
    run.extend(["--tmpfs", "/var/lib/postgresql", "postgres:18-alpine"]);
    run.extend(["-c", "fsync=off", "-c", "max_connections=200"]);
    docker(&run);
    let process = std::process::id();
    let script =
        format!("while kill -0 {process} 2>/dev/null; do sleep 1; done; docker rm -f {name}");
    #[expect(clippy::zombie_processes, reason = "it ends after this process")]
    Command::new("setsid")
        .args(["sh", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let port = docker(&["port", &name, "5432/tcp"]);
    let port = port.lines().next().unwrap().rsplit(':').next().unwrap();
    let port: u16 = port.parse().unwrap();
    for _ in 0..600 {
        if let Some(server) = try_connect(port, "postgres", "postgres").await {
            let roles = "CREATE ROLE wallet_watch LOGIN; CREATE ROLE wallet_recovery LOGIN";
            server.batch_execute(roles).await.unwrap();
            return port;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("no database");
}

/// A new database with these statements; returns its name.
pub(crate) async fn database(scripts: &[&str]) -> String {
    let server = connect("postgres", "postgres").await;
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let name = format!("d{n}");
    let create = format!("CREATE DATABASE {name}");
    server.batch_execute(&create).await.unwrap();
    let client = connect("postgres", &name).await;
    for script in scripts {
        client.batch_execute(script).await.unwrap();
    }
    name
}

/// The migrations of the watch, so that the books are read as they are really built.
#[allow(dead_code, reason = "not every test reads the books")]
pub(crate) const BOOKS: [&str; 4] = [
    include_str!("../../../watch/watch/migrations/0001_books.sql"),
    include_str!("../../../watch/watch/migrations/0002_stops.sql"),
    include_str!("../../../watch/watch/migrations/0003_verdicts.sql"),
    include_str!("../../../watch/watch/migrations/0004_outside.sql"),
];
