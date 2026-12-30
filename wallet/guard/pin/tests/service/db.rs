// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One server for the run, in a container that ends with the process, and one database for each
//! test, copied from a template that has the migrations.

use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use tokio::sync::OnceCell;
use tokio_postgres::{Client, Config, NoTls};

static NAME: OnceLock<String> = OnceLock::new();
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
    let name = NAME.get_or_init(|| format!("wallet-w1-11-{}", std::process::id()));
    docker(&[
        "run",
        "-d",
        "--name",
        name,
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
        "max_connections=400",
    ]);
    let script = format!(
        "while kill -0 {} 2>/dev/null; do sleep 1; done; docker rm -f {name}",
        std::process::id()
    );
    Command::new("setsid")
        .args(["sh", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let port = docker(&["port", name, "5432/tcp"]);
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
        .batch_execute("CREATE DATABASE template_pin")
        .await
        .unwrap();
    let template = connect(port, "postgres", "template_pin").await;
    for (_, sql) in wallet_pin::MIGRATIONS {
        template.batch_execute(sql).await.unwrap();
    }
    port
}

pub fn config(port: u16, user: &str, database: &str) -> Config {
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

/// A database of one test.
pub struct Db {
    pub port: u16,
    pub name: String,
    /// As the owner of the tables.
    pub owner: Client,
}

impl Db {
    pub async fn new() -> Self {
        let port = *PORT.get_or_init(start).await;
        let name = format!("t{}", NEXT.fetch_add(1, Ordering::SeqCst));
        let server = connect(port, "postgres", "postgres").await;
        let create = format!("CREATE DATABASE {name} TEMPLATE template_pin");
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

    /// A connection with the role of the module.
    pub async fn as_module(&self) -> Client {
        connect(self.port, "wallet_pin", &self.name).await
    }

    pub async fn count(&self, query: &str) -> i64 {
        let row = self.owner.query_one(query, &[]).await.unwrap();
        row.get(0)
    }

    pub async fn run(&self, sql: &str) {
        self.owner.batch_execute(sql).await.unwrap();
    }

    /// Every row of every table as text.
    pub fn dump(&self) -> String {
        let container = NAME.get().unwrap();
        docker(&[
            "exec",
            container,
            "pg_dump",
            "-U",
            "postgres",
            "--data-only",
            "--inserts",
            &self.name,
        ])
    }
}
