// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One database server for all tests, and a database for each from one template.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use tokio::sync::OnceCell;
use tokio_postgres::{Client, Config, NoTls};

static PORT: OnceCell<u16> = OnceCell::const_new();
static NEXT: AtomicU32 = AtomicU32::new(0);

fn docker(arguments: &[&str]) -> String {
    let output = Command::new("docker").args(arguments).output().unwrap();
    let fault = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "docker {arguments:?}: {fault}");
    String::from_utf8(output.stdout).unwrap()
}

pub fn config(port: u16, user: &str, database: &str) -> Config {
    let mut config = Config::new();
    config.host("127.0.0.1").port(port);
    config.user(user).dbname(database);
    config
}

pub async fn connect(port: u16, user: &str, database: &str) -> Option<Client> {
    let (client, connection) = config(port, user, database).connect(NoTls).await.ok()?;
    tokio::spawn(connection);
    Some(client)
}

async fn start() -> u16 {
    let name = format!("wallet-w1-09-gate-{}", std::process::id());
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
        if connect(port, "postgres", "postgres").await.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let owner = connect(port, "postgres", "postgres").await.unwrap();
    let create = "CREATE DATABASE template_gate";
    owner.batch_execute(create).await.unwrap();
    let template = connect(port, "postgres", "template_gate").await.unwrap();
    for (_, sql) in wallet_gate::MIGRATIONS {
        template.batch_execute(sql).await.unwrap();
    }
    port
}

/// A new database from the template, and the port of the server.
pub async fn create() -> (u16, String) {
    let port = *PORT.get_or_init(start).await;
    let name = format!("gate_{}", NEXT.fetch_add(1, Ordering::SeqCst));
    let admin = connect(port, "postgres", "postgres").await.unwrap();
    let create = format!("CREATE DATABASE {name} TEMPLATE template_gate");
    // Two copies of the template at once are refused for a moment.
    while admin.batch_execute(&create).await.is_err() {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    (port, name)
}
