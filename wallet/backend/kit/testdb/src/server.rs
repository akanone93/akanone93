// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The container with the server, and the databases in it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use kit_db::{Config, Database, KIT_MIGRATIONS, Limits, Migration, NoTls, Program};
use tokio::runtime;
use tokio::sync::{Mutex, OnceCell};
use tokio_postgres::{Error as PgError, SimpleQueryMessage};

const IMAGE: &str = "postgres:18-alpine";
const BOOTSTRAP: &str = include_str!("../../../migrations/bootstrap.sql");

/// The file that fills the disk.
const FILLER: &str = "/var/lib/postgresql/filler";

/// How the server treats the disk.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speed {
    /// Never waits for the disk.
    Test,
    /// Waits for the disk before it confirms a completion.
    Durable,
    /// As the first, on a disk so small that a test can fill it.
    Small,
}

impl Speed {
    fn options(self) -> &'static str {
        match self {
            Self::Test | Self::Small => {
                "-c fsync=off -c deadlock_timeout=100ms -c max_connections=200"
            }
            Self::Durable => {
                "-c shared_buffers=1GB -c max_wal_size=8GB -c wal_compression=on \
                 -c max_connections=200"
            }
        }
    }
}

pub(crate) struct Server {
    port: u16,
    /// The folder of the local socket, where the way through the network would cost too much.
    socket: Option<PathBuf>,
    /// Migrated databases by their migrations, from which those of the tests are copied. Roles
    /// belong to the whole server, so migrations never run side by side.
    templates: Mutex<BTreeMap<String, String>>,
    _keeps_running: Child,
}

static SERVER: OnceCell<Server> = OnceCell::const_new();
static NEXT: AtomicU32 = AtomicU32::new(1);

#[expect(
    clippy::disallowed_types,
    clippy::expect_used,
    reason = "only tests use this crate, and a failed step stops the test"
)]
fn docker(arguments: &[&str]) -> Result<String, String> {
    let output = Command::new("docker")
        .args(arguments)
        .output()
        .expect("docker is installed");
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the name of the container is given to the test"
)]
fn container_name() -> String {
    let start = std::env::var("WALLET_DB_CONTAINER");
    let start = start.unwrap_or_else(|_| "wallet-testdb".to_owned());
    format!("{start}-{}", std::process::id())
}

impl Server {
    pub(crate) async fn running(speed: Speed) -> &'static Self {
        SERVER.get_or_init(|| Self::start(speed)).await
    }

    #[expect(
        clippy::disallowed_types,
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "only tests use this crate, and a failed step stops the test"
    )]
    async fn start(speed: Speed) -> Self {
        let name = container_name();
        // The server lives as long as its input is open, so it ends with the tests in every case.
        let run = format!(
            "docker-entrypoint.sh postgres {} >/dev/null 2>&1 & server=$!; cat >/dev/null; \
             kill $server; wait $server",
            speed.options()
        );
        let socket = (speed == Speed::Durable).then(|| std::env::temp_dir().join(&name));
        let mut command = Command::new("docker");
        command.args([
            "run",
            "--rm",
            "-i",
            "--name",
            &name,
            "-p",
            "127.0.0.1::5432",
        ]);
        command.args(["-e", "POSTGRES_HOST_AUTH_METHOD=trust", "--shm-size", "1g"]);
        if let Some(folder) = &socket {
            std::fs::create_dir_all(folder).unwrap();
            command.arg("-v");
            command.arg(format!("{}:/var/run/postgresql", folder.display()));
        }
        if speed == Speed::Small {
            command.args(["--tmpfs", "/var/lib/postgresql:rw,size=640m"]);
        }
        command.args(["--entrypoint", "sh", IMAGE, "-c", &run]);
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("docker is installed");
        wait_for(&name).await;
        let address = docker(&["port", &name, "5432/tcp"]).unwrap();
        let first = address.lines().next().unwrap();
        let port = first.rsplit(':').next().unwrap().parse().unwrap();
        let server = Self {
            port,
            socket,
            templates: Mutex::default(),
            _keeps_running: child,
        };
        server.psql("postgres", "postgres", &[BOOTSTRAP]).unwrap();
        server
    }

    /// Writes until the disk of the server takes nothing more.
    pub(crate) fn fill() {
        let write = format!("dd if=/dev/zero of={FILLER} bs=1M 2>/dev/null; true");
        let done = docker(&["exec", &container_name(), "sh", "-c", &write]);
        assert!(done.is_ok(), "{done:?}");
    }

    /// Takes back what [`fill`](Self::fill) wrote, and starts the server again if it has ended
    /// for want of space.
    pub(crate) fn empty() {
        let free = format!(
            "rm -f {FILLER}; pg_isready -q -U postgres || \
             su postgres -c 'pg_ctl start -w -s -D \"$PGDATA\" -o \"-c listen_addresses=* {}\"' \
             >/dev/null 2>&1; pg_isready -q -t 60 -U postgres",
            Speed::Small.options()
        );
        let done = docker(&["exec", &container_name(), "sh", "-c", &free]);
        assert!(done.is_ok(), "{done:?}");
    }

    /// Writes into the configuration how the server is reached.
    pub(crate) fn reach(&self, config: &mut Config) {
        match &self.socket {
            Some(folder) => config.host_path(folder),
            None => config.host("127.0.0.1").port(self.port),
        };
    }

    #[expect(
        clippy::unwrap_used,
        reason = "only tests use this crate, and a failed step stops the test"
    )]
    pub(crate) fn psql(
        &self,
        database: &str,
        user: &str,
        statements: &[&str],
    ) -> Result<String, String> {
        let mut config = Config::new();
        self.reach(&mut config);
        config.user(user).dbname(database);
        // The caller may stand inside a runtime, so the question has a thread of its own.
        thread::scope(|scope| scope.spawn(|| asked(&config, statements)).join().unwrap())
    }

    /// A new database with these migrations, and its name.
    pub(crate) async fn database(&self, migrations: &[Migration]) -> String {
        let template = self.template(migrations).await;
        self.create("test", &template)
    }

    async fn template(&self, migrations: &[Migration]) -> String {
        let mut templates = self.templates.lock().await;
        let content = format!("{migrations:?}");
        if let Some(name) = templates.get(&content) {
            return name.clone();
        }
        let name = self.create("base", "template0");
        self.migrate(&name, migrations).await;
        templates.insert(content, name.clone());
        name
    }

    #[expect(
        clippy::unwrap_used,
        reason = "only tests use this crate, and a failed step stops the test"
    )]
    fn create(&self, kind: &str, template: &str) -> String {
        let name = format!("{kind}_{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let create = format!("CREATE DATABASE {name} TEMPLATE {template} OWNER wallet_owner");
        self.psql("postgres", "postgres", &[&create]).unwrap();
        name
    }

    #[expect(
        clippy::unwrap_used,
        reason = "only tests use this crate, and a failed step stops the test"
    )]
    async fn migrate(&self, name: &str, migrations: &[Migration]) {
        let mut config = Config::new();
        self.reach(&mut config);
        config.user("wallet_owner").dbname(name);
        let program = Program {
            instance: "test-1".to_owned(),
            build: kit_db::Digest::new([9; 32]),
        };
        let limits = Limits {
            connections: 1,
            ..crate::LIMITS
        };
        let database = Database::open(config, NoTls, program, limits).unwrap();
        let steps = [KIT_MIGRATIONS, migrations].concat();
        let applied = crate::context(&database, "migration").migrate(&steps).await;
        assert_eq!(applied, Ok(steps.len()));
        drop(database);
        // A database is copied only while nobody is connected to it.
        let end = format!(
            "SELECT pg_terminate_backend(pid, 5000) FROM pg_stat_activity WHERE datname = '{name}'"
        );
        self.psql("postgres", "postgres", &[&end]).unwrap();
    }
}

/// Carries out the statements one after the other in one session and stops at the first fault.
/// Answers the rows as `psql -qAt` writes them, and a fault as `psql` does with all its parts.
#[expect(
    clippy::unwrap_used,
    reason = "only tests use this crate, and a failed step stops the test"
)]
fn asked(config: &Config, statements: &[&str]) -> Result<String, String> {
    let runtime = runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (client, connection) = config.connect(NoTls).await.map_err(|e| fault(&e))?;
        let work = async move {
            let mut lines = Vec::new();
            let mut outcome = Ok(());
            for statement in statements {
                match client.simple_query(statement).await {
                    Ok(answers) => lines.extend(answers.iter().filter_map(line)),
                    Err(error) => {
                        meant(&error, statement);
                        outcome = Err(fault(&error));
                        break;
                    }
                }
            }
            (lines, outcome)
        };
        // Both end before the answer: the next step may need that nobody is connected any more.
        let ((lines, outcome), _) = tokio::join!(work, connection);
        outcome.map(|()| lines.join("\n").trim().to_owned())
    })
}

/// A statement that the server cannot even read proves no refusal, so the test must not pass:
/// syntax, table, column, function, object or schema that does not exist, a value of a wrong type.
fn meant(error: &PgError, statement: &str) {
    const UNREADABLE: [&str; 8] = [
        "42601", "42P01", "42703", "42883", "42704", "3F000", "42804", "42P02",
    ];
    let code = error.code().map_or("", |code| code.code());
    assert!(
        !UNREADABLE.contains(&code),
        "the statement of the test is wrong, not refused: {error:?}: {statement}"
    );
}

fn line(answer: &SimpleQueryMessage) -> Option<String> {
    let SimpleQueryMessage::Row(row) = answer else {
        return None;
    };
    let values = (0..row.len()).map(|place| row.get(place).unwrap_or_default());
    Some(values.collect::<Vec<_>>().join("|"))
}

fn fault(error: &PgError) -> String {
    let Some(of) = error.as_db_error() else {
        return format!("{error:?}");
    };
    let first = format!("{}:  {}: {}", of.severity(), of.code().code(), of.message());
    let parts = [
        ("DETAIL", of.detail()),
        ("HINT", of.hint()),
        ("CONTEXT", of.where_()),
        ("SCHEMA NAME", of.schema()),
        ("TABLE NAME", of.table()),
        ("COLUMN NAME", of.column()),
        ("CONSTRAINT NAME", of.constraint()),
    ];
    let parts = parts.into_iter();
    let named = parts.filter_map(|(name, part)| part.map(|part| format!("{name}:  {part}")));
    [first]
        .into_iter()
        .chain(named)
        .collect::<Vec<_>>()
        .join("\n")
}

#[expect(
    clippy::panic,
    reason = "only tests use this crate, and a failed step stops the test"
)]
async fn wait_for(name: &str) {
    let ready = || {
        docker(&[
            "exec",
            name,
            "pg_isready",
            "-h",
            "127.0.0.1",
            "-U",
            "postgres",
        ])
    };
    for _ in 0..300 {
        if ready().is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("the server did not start within a minute");
}
