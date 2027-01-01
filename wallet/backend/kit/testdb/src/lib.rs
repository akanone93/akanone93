// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A PostgreSQL server for tests: one container for a test program, one database for each test.
//!
//! **For tests only.** This crate starts programs, trusts every sign-in and stops on the first
//! fault, so it stands under `[dev-dependencies]` and nowhere else. It is never published.
//!
//! ```no_run
//! # async fn test(migrations: &[kit_db::Migration]) {
//! let db = kit_testdb::TestDb::new(migrations).await;
//! let mut ctx = db.context("engine", "worker");
//! assert_eq!(db.ask("SELECT 1"), "1");
//! # }
//! ```
//!
//! The container is called `wallet-testdb-<process>`, or by the text in the variable
//! `WALLET_DB_CONTAINER` in place of `wallet-testdb`. It ends with the test program, also when
//! that is killed.
mod server;

use std::time::Duration;

use kit_db::{
    Config, Context, Database, Deadline, Digest, Limits, Migration, NoTls, Principal, Program,
    Request, Trace,
};

use crate::server::{Server, Speed};

/// The limits of the connections that [`TestDb::context`] opens.
pub const LIMITS: Limits = Limits {
    connections: 4,
    statement: Duration::from_secs(20),
    lock_wait: Duration::from_secs(10),
};

/// A database that belongs to one test. It has the migrations of the kit and those that the
/// test names; nothing of another test is ever in it.
pub struct TestDb {
    server: &'static Server,
    name: String,
}

impl TestDb {
    /// A new database with the migrations of the kit and then these.
    pub async fn new(migrations: &[Migration]) -> Self {
        Self::made(Speed::Test, migrations).await
    }

    /// The same on a server that waits for the disk at every completion, as a real one does.
    /// Only the first database of a program decides what kind of server it gets.
    pub async fn durable(migrations: &[Migration]) -> Self {
        Self::made(Speed::Durable, migrations).await
    }

    /// The same on a server whose disk a test can fill. Such a test is the only one of its
    /// program, because the whole server stops with its disk.
    pub async fn small(migrations: &[Migration]) -> Self {
        Self::made(Speed::Small, migrations).await
    }

    /// Fills the disk of a [`small`](Self::small) server to the last byte.
    pub fn fill_disk(&self) {
        Server::fill();
    }

    /// Frees the disk again and waits until the server answers.
    pub fn free_disk(&self) {
        Server::empty();
    }

    async fn made(speed: Speed, migrations: &[Migration]) -> Self {
        let server = Server::running(speed).await;
        let name = server.database(migrations).await;
        Self { server, name }
    }

    /// Connections of a part, by its sign-in, with these limits.
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        clippy::unwrap_used,
        reason = "only tests use this crate, and a failed step stops the test"
    )]
    pub fn open(&self, part: &str, limits: Limits) -> Database {
        let mut config = Config::new();
        self.server.reach(&mut config);
        config.user(part).dbname(&self.name);
        let program = Program {
            instance: "test-1".to_owned(),
            build: Digest::new([9; 32]),
        };
        Database::open(config, NoTls, program, limits).unwrap()
    }

    /// A context for a principal, with connections of its own and enough time for every test.
    #[must_use]
    pub fn context(&self, part: &str, principal: &str) -> Context {
        context(&self.open(part, LIMITS), principal)
    }

    /// Runs statements in one session as a person with this sign-in would. The answer of a
    /// refusal is the text of the server with its code.
    ///
    /// # Errors
    /// What the server says when it refuses a statement.
    pub fn psql(&self, user: &str, statements: &[&str]) -> Result<String, String> {
        self.server.psql(&self.name, user, statements)
    }

    /// The answer to a question of the test, asked as the administrator of the server.
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        clippy::unwrap_used,
        reason = "only tests use this crate, and a failed step stops the test"
    )]
    pub fn ask(&self, question: &str) -> String {
        self.psql("postgres", &[question]).unwrap()
    }
}

/// A database ends with its test, not with the program: one that checks a whole interface makes
/// hundreds, which would fill the disk. A server that a test has stopped needs no answer.
impl Drop for TestDb {
    fn drop(&mut self) {
        let end = format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.name);
        drop(self.server.psql("postgres", "postgres", &[&end]));
    }
}

/// A context for a principal on kept connections, with enough time for every test.
#[must_use]
#[expect(
    clippy::missing_panics_doc,
    clippy::unwrap_used,
    reason = "only tests use this crate, and a failed step stops the test"
)]
pub fn context(database: &Database, principal: &str) -> Context {
    let request = Request {
        trace: Trace::new([7; 16]),
        hash: Digest::new([8; 32]),
        principal: Principal::parse(principal).unwrap(),
    };
    Context::new(database, Deadline::after(Duration::from_secs(60)), request)
}
