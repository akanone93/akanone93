// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One server for the run, in a container that ends with the process, and one database for each
//! test, with the schema of the guard.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use deadpool_postgres::{Manager, Pool};
use tokio::sync::OnceCell;
use tokio_postgres::{Client, Config, NoTls};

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

/// Starts the server and a watcher that removes it when this process has ended.
async fn start() -> u16 {
    let name = format!("wallet-w1-09-{}", std::process::id());
    let trust = "POSTGRES_HOST_AUTH_METHOD=trust";
    docker(&[
        "run",
        "-d",
        "--name",
        &name,
        "-e",
        trust,
        "-p",
        "127.0.0.1::5432",
        "--tmpfs",
        "/var/lib/postgresql",
        "postgres:18-alpine",
        "-c",
        "fsync=off",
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
    let port = port.lines().next().unwrap().rsplit(':').next().unwrap();
    let port: u16 = port.parse().unwrap();
    for _ in 0..600 {
        if try_connect(port, "postgres", "postgres").await.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let owner = connect(port, "postgres", "postgres").await;
    owner
        .batch_execute("CREATE DATABASE template_guard")
        .await
        .unwrap();
    let template = connect(port, "postgres", "template_guard").await;
    for (_, sql) in crate::MIGRATIONS {
        template.batch_execute(sql).await.unwrap();
    }
    port
}

fn config(port: u16, user: &str, database: &str) -> Config {
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(port)
        .user(user)
        .dbname(database);
    config
}

async fn try_connect(port: u16, user: &str, database: &str) -> Option<Client> {
    let (client, connection) = config(port, user, database).connect(NoTls).await.ok()?;
    tokio::spawn(connection);
    Some(client)
}

async fn connect(port: u16, user: &str, database: &str) -> Client {
    try_connect(port, user, database).await.unwrap()
}

/// A pool that signs in as the program does.
pub(crate) fn pool(port: u16, database: &str) -> Pool {
    let manager = Manager::new(config(port, "wallet_guard", database), NoTls);
    Pool::builder(manager).max_size(4).build().unwrap()
}

/// A database of one test.
pub(crate) struct Db {
    pub(crate) port: u16,
    pub(crate) name: String,
    /// As the owner of the tables.
    pub(crate) owner: Client,
}

impl Db {
    pub(crate) async fn new() -> Self {
        let port = *PORT.get_or_init(start).await;
        let name = format!("t{}", NEXT.fetch_add(1, Ordering::SeqCst));
        let server = connect(port, "postgres", "postgres").await;
        let create = format!("CREATE DATABASE {name} TEMPLATE template_guard");
        // Copying a template fails while another copy of it runs.
        for attempt in 0.. {
            match server.batch_execute(&create).await {
                Ok(()) => break,
                Err(fault) => assert!(attempt < 100, "{fault}"),
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let owner = connect(port, "postgres", &name).await;
        Self { port, name, owner }
    }

    /// Another connection of the owner.
    pub(crate) async fn as_owner_again(&self) -> Client {
        connect(self.port, "postgres", &self.name).await
    }

    /// Returns when so many connections of this database wait for a lock.
    pub(crate) async fn waiting(&self, connections: i64) {
        let query = "SELECT count(*) FROM pg_stat_activity \
                     WHERE datname = current_database() AND wait_event_type = 'Lock'";
        for _ in 0..1000 {
            if self.count(query).await >= connections {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("nothing waits for a lock");
    }

    pub(crate) async fn as_module(&self) -> Client {
        connect(self.port, "wallet_guard", &self.name).await
    }

    pub(crate) async fn count(&self, query: &str) -> i64 {
        self.owner.query_one(query, &[]).await.unwrap().get(0)
    }

    pub(crate) async fn run(&self, sql: &str) {
        self.owner.batch_execute(sql).await.unwrap();
    }
}
