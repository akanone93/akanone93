// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One container for the whole test program and one database for each test. The tests of the
//! other crates that need a database use this file too.

#![allow(
    clippy::disallowed_types,
    reason = "the server runs in a container, started by docker"
)]

use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use kit_db::{
    Config, Context, Database, Deadline, Digest, KIT_MIGRATIONS, Limits, Migration, NoTls,
    Principal, Program, Request, RowId, Trace,
};
use tokio::sync::{Mutex, MutexGuard, OnceCell};

pub(crate) const SAMPLE: Migration = Migration::new(10, "0010_sample", include_str!("sample.sql"));

const IMAGE: &str = "postgres:18-alpine";
/// The server lives as long as its input is open, so it ends with the tests in every case.
const RUN: &str = "docker-entrypoint.sh postgres -c fsync=off -c deadlock_timeout=100ms \
    >/dev/null 2>&1 & server=$!; cat >/dev/null; kill $server; wait $server";

struct Server {
    name: String,
    port: u16,
    _keeps_running: Child,
}

static SERVER: OnceCell<Server> = OnceCell::const_new();
static NEXT: AtomicU32 = AtomicU32::new(1);
/// Roles belong to the whole server, so migrations of two databases do not run side by side.
static MIGRATES: Mutex<()> = Mutex::const_new(());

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
    let name = std::env::var("WALLET_DB_CONTAINER").unwrap_or_else(|_| "wallet-kit-db".to_owned());
    // Test programs that run one after the other never wait for the end of the last container.
    format!("{name}-{}", std::process::id())
}

async fn start() -> Server {
    let name = container_name();
    let child = Command::new("docker")
        .args([
            "run",
            "--rm",
            "-i",
            "--name",
            &name,
            "-p",
            "127.0.0.1::5432",
        ])
        .args([
            "-e",
            "POSTGRES_HOST_AUTH_METHOD=trust",
            "--entrypoint",
            "sh",
            IMAGE,
            "-c",
            RUN,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("docker is installed");
    let ready = || {
        docker(&[
            "exec",
            &name,
            "pg_isready",
            "-h",
            "127.0.0.1",
            "-U",
            "postgres",
        ])
    };
    for _ in 0..300 {
        if ready().is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    ready().expect("the server starts within a minute");
    let address = docker(&["port", &name, "5432/tcp"]).unwrap();
    let port = address
        .lines()
        .next()
        .unwrap()
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let server = Server {
        name,
        port,
        _keeps_running: child,
    };
    let bootstrap = include_str!("../../../../migrations/bootstrap.sql");
    server.psql("postgres", "postgres", &[bootstrap]).unwrap();
    server.create("base", "template0");
    let base = TestDb {
        server: &server,
        name: "base".to_owned(),
    };
    let mut context = base.context("wallet_owner");
    let steps = [KIT_MIGRATIONS, &[SAMPLE]].concat();
    assert_eq!(context.migrate(&steps).await, Ok(steps.len()));
    base.ask("SELECT pg_terminate_backend(pid, 5000) FROM pg_stat_activity WHERE datname = 'base' AND pid <> pg_backend_pid()");
    server
}

impl Server {
    fn psql(&self, database: &str, user: &str, statements: &[&str]) -> Result<String, String> {
        let mut arguments = vec![
            "exec", &self.name, "psql", "-qAtX", "-U", user, "-d", database,
        ];
        arguments.extend(["-v", "ON_ERROR_STOP=1", "-v", "VERBOSITY=verbose"]);
        for statement in statements {
            arguments.extend(["-c", statement]);
        }
        docker(&arguments)
    }

    fn create(&self, name: &str, template: &str) {
        let create = format!("CREATE DATABASE {name} TEMPLATE {template} OWNER wallet_owner");
        self.psql("postgres", "postgres", &[&create]).unwrap();
    }
}

/// A database that belongs to one test.
pub(crate) struct TestDb<'a> {
    server: &'a Server,
    pub(crate) name: String,
}

/// A database with the kit and the sample modules.
pub(crate) async fn migrated() -> TestDb<'static> {
    database_from("base").await
}

/// An empty database, and the right to run migrations alone.
pub(crate) async fn empty() -> (TestDb<'static>, MutexGuard<'static, ()>) {
    let database = database_from("template0").await;
    (database, MIGRATES.lock().await)
}

async fn database_from(template: &str) -> TestDb<'static> {
    let server = SERVER.get_or_init(start).await;
    let name = format!("test_{}", NEXT.fetch_add(1, Ordering::Relaxed));
    server.create(&name, template);
    TestDb { server, name }
}

pub(crate) const LIMITS: Limits = Limits {
    connections: 4,
    statement: Duration::from_secs(10),
    lock_wait: Duration::from_secs(5),
};

pub(crate) fn request() -> Request {
    Request {
        trace: Trace::new([7; 16]),
        hash: Digest::new([8; 32]),
        principal: Principal::parse("pty_tester").unwrap(),
    }
}

impl TestDb<'_> {
    pub(crate) fn port(&self) -> u16 {
        self.server.port
    }

    pub(crate) fn open_at(&self, port: u16, user: &str, limits: Limits) -> Database {
        let mut config = Config::new();
        config
            .host("127.0.0.1")
            .port(port)
            .user(user)
            .dbname(&self.name);
        let program = Program {
            instance: "test-1".to_owned(),
            build: Digest::new([9; 32]),
        };
        Database::open(config, NoTls, program, limits).unwrap()
    }

    pub(crate) fn open(&self, user: &str) -> Database {
        self.open_at(self.server.port, user, LIMITS)
    }

    /// A context with connections of its own.
    pub(crate) fn context(&self, user: &str) -> Context {
        context(&self.open(user))
    }

    /// Runs statements in one session as a person with this sign-in would.
    pub(crate) fn psql(&self, user: &str, statements: &[&str]) -> Result<String, String> {
        self.server.psql(&self.name, user, statements)
    }

    /// Runs statements in one transaction with a cause, as the role of the sample module, the
    /// way a hostile program with the sign-in of its part could.
    pub(crate) fn as_module(&self, statements: &[&str]) -> Result<String, String> {
        let open = "SELECT 1 FROM kit.open_cause('by-hand', sha256('a'), 'sample.ByHand',
            '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let start = ["BEGIN", open, "SET LOCAL ROLE sample_write"];
        self.psql("part_one", &[&start, statements, &["COMMIT"]].concat())
    }

    /// The answer to a question of the test, asked as the administrator of the server.
    pub(crate) fn ask(&self, question: &str) -> String {
        self.psql("postgres", &[question]).unwrap()
    }
}

/// A context for a request with this principal and content.
pub(crate) fn context_for(database: &Database, principal: &str, content: u8) -> Context {
    let request = Request {
        hash: Digest::new([content; 32]),
        principal: Principal::parse(principal).unwrap(),
        ..request()
    };
    Context::new(database, Deadline::after(Duration::from_secs(30)), request)
}

/// A context on kept connections with enough time for every test.
pub(crate) fn context(database: &Database) -> Context {
    Context::new(
        database,
        Deadline::after(Duration::from_secs(30)),
        request(),
    )
}

pub(crate) fn id(number: u8) -> RowId {
    RowId::new([number; 16])
}
