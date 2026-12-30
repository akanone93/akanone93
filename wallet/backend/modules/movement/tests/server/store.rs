// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database of a test, also as seen by the program that the test has started.

use kit_db::Database;
use kit_testdb::TestDb;

/// The database: its own, or that of the test that started this program.
pub(crate) enum Store {
    Own(TestDb),
    Shared {
        container: String,
        name: String,
        port: u16,
    },
}

/// What `docker` answers.
#[expect(clippy::disallowed_types, reason = "the test reads its own database")]
pub(crate) fn docker(arguments: &[&str]) -> String {
    let output = std::process::Command::new("docker")
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{arguments:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

impl Store {
    pub(crate) fn ask(&self, question: &str) -> String {
        match self {
            Self::Own(db) => db.ask(question),
            Self::Shared {
                container, name, ..
            } => docker(&[
                "exec", container, "psql", "-qAtX", "-U", "postgres", "-d", name, "-c", question,
            ]),
        }
    }

    /// Statements of one user in the database of the test.
    pub(crate) fn psql(&self, user: &str, statements: &[&str]) -> Result<String, String> {
        match self {
            Self::Own(db) => db.psql(user, statements),
            Self::Shared { .. } => unreachable!("only for the test that owns the database"),
        }
    }

    pub(crate) fn open(&self) -> Database {
        match self {
            Self::Own(db) => db.open("engine", kit_testdb::LIMITS),
            Self::Shared { name, port, .. } => {
                let mut config = kit_db::Config::new();
                config.host("127.0.0.1").port(*port);
                config.user("engine").dbname(name);
                let program = kit_db::Program {
                    instance: "child".to_owned(),
                    build: kit_db::Digest::new([9; 32]),
                };
                Database::open(config, kit_db::NoTls, program, kit_testdb::LIMITS).unwrap()
            }
        }
    }
}
