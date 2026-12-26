// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Each module of the program as a real process against a real database: start, one call over
//! TLS, what is refused without the other side, and its record.

#![allow(
    unreachable_pub,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::similar_names
)]

#[path = "../../../kit/program/tests/all/authority.rs"]
mod authority;

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use authority::{Authority, NOW};
use kit_contract::Module;
use kit_ids::{CellId, SystemClock};
use kit_program::applied::APPLIED_MIGRATION;
use kit_program::client::{self, Answer, CallFault, Request, Target};
use kit_program::tls::FolderSource;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, EdgePart, Home, PASS_MIGRATION, Part};
use kit_testdb::TestDb;
use proofs::Env;

const CELL: &str = "cel_01m8qedc00e008000000000001";
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part,
    }
}

/// The server, killed with its test also when the test fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

fn free_port() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

fn database_address() -> String {
    let name = format!("wallet-testdb-{}", std::process::id());
    let out = Command::new("docker")
        .args(["port", &name, "5432/tcp"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().next().unwrap().to_owned()
}

struct Installation {
    folder: PathBuf,
    listen: SocketAddr,
    health: SocketAddr,
    authority: Authority,
    server: Part,
}

impl Installation {
    fn new(db: &TestDb, module: Module) -> Self {
        let server = Part::home(module).unwrap();
        let own_folder = format!("{}-{}", module.name(), db.ask("SELECT current_database()"));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(own_folder);
        let authority = Authority::new();
        let own = authority.issue(&[&home(server).identity(server)], NOW);
        authority.folder(&folder.join("certificates"), &own);
        std::fs::create_dir_all(folder.join("keys")).unwrap();
        let key = "07".repeat(32);
        std::fs::write(
            folder.join("keys/module"),
            format!("mark {key}\nseal {key}\n"),
        )
        .unwrap();
        let (listen, health) = (free_port(), free_port());
        let database = database_address();
        let name = db.ask("SELECT current_database()");
        let at = folder.to_str().unwrap();
        let file = format!(
            "module = {}\ncell.id = {CELL}\ncell.environment = test\n\
             server.listen = {listen}\nserver.health = {health}\nserver.shutdownGrace = 5s\n\
             database.address = {database}\ndatabase.name = {name}\n\
             certificates.folder = {at}/certificates\nkeys.folder = {at}/keys\n",
            module.name()
        );
        std::fs::write(folder.join("service.conf"), file).unwrap();
        Self {
            folder,
            listen,
            health,
            authority,
            server,
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_service"));
        command.arg(self.folder.join("service.conf")).env_clear();
        command
    }

    fn start(&self) -> Running {
        let log = std::fs::File::create(self.folder.join("log")).unwrap();
        let mut command = self.command();
        command.stdout(Stdio::null()).stderr(Stdio::from(log));
        let mut child = command.spawn().map(Running).unwrap();
        for _ in 0..200 {
            if self.ready() {
                return child;
            }
            if child.0.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = std::fs::read_to_string(self.folder.join("log")).unwrap();
        panic!("not ready: {log}");
    }

    fn ready(&self) -> bool {
        let Ok(mut socket) = TcpStream::connect(self.health) else {
            return false;
        };
        drop(socket.set_read_timeout(Some(Duration::from_secs(5))));
        let mut answer = String::new();
        drop(socket.write_all(b"GET /readyz HTTP/1.1\r\nhost: a\r\n\r\n"));
        drop(socket.read_to_string(&mut answer));
        answer.starts_with("HTTP/1.1 200")
    }

    async fn ask(
        &self,
        from: Part,
        module: Option<Module>,
        (service, operation): (&'static str, &str),
        headers: &[(&str, &str)],
    ) -> Result<Answer, CallFault> {
        let identity = self
            .authority
            .issue(&[&home(self.server).identity(from)], NOW);
        let folder = self.folder.join(from.name().replace('/', "-"));
        let source = Arc::new(FolderSource::new(self.authority.folder(&folder, &identity)));
        let target = Target {
            part: self.server,
            address: self.listen,
            service,
            boundaries: kit_flow::Boundaries::default(),
        };
        let purpose = module.and_then(|m| m.purposes().first().copied());
        let request = Request {
            operation,
            module,
            purpose: purpose.unwrap_or(""),
            body: b"{}",
            time: Duration::from_secs(10),
            headers,
        };
        client::call(source, home(from), &target, request, Arc::new(SystemClock)).await
    }
}

async fn database(module: Module, schema: &str) -> TestDb {
    let own: &[_] = match module {
        Module::Messages => messages::MIGRATIONS,
        Module::Operations => operations::MIGRATIONS,
        Module::Trust => trust::MIGRATIONS,
        Module::Support => support::MIGRATIONS,
        Module::Reach => reach::MIGRATIONS,
        _ => reporting::MIGRATIONS,
    };
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit.into_iter().chain(own.iter().copied()).collect();
    let db = TestDb::new(&all).await;
    let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
    db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
        .unwrap();
    db
}

fn denied(db: &TestDb, schema: &str) -> String {
    db.ask(&format!(
        "SELECT count(*) FROM {schema}.kit_records WHERE kind = 'denied'"
    ))
}

// Verifies: ARC-004, ARC-005, ARC-036, ARC-087, ARC-042.
#[tokio::test(flavor = "multi_thread")]
async fn messages_runs_and_refuses_what_nobody_there_can_answer() {
    let db = database(Module::Messages, "message").await;
    let installation = Installation::new(&db, Module::Messages);
    let _child = installation.start();
    let cards = Part::home(Module::Cards).unwrap();
    let send = ("wallet.v1.MessageService", "Send");
    let key = [("wallet-key", "00000000-0000-7000-8000-000000000001")];
    let answer = installation
        .ask(cards, Some(Module::Cards), send, &key)
        .await
        .unwrap();
    let body = String::from_utf8(answer.body).unwrap();
    assert_eq!(answer.status, 400, "{body}");
    assert!(body.contains("WLT-"), "{body}");
    // A module that the certificate does not bear.
    let claim = installation
        .ask(cards, Some(Module::Lending), send, &key)
        .await
        .unwrap();
    assert_eq!(claim.status, 403);
    assert_ne!(denied(&db, "message"), "0");
}

// Verifies: ARC-004, ARC-036, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn operations_and_reporting_run_and_refuse_persons_without_keys() {
    let cases = [
        (
            Module::Operations,
            "operations",
            "wallet.v1.OpsService",
            "ListViews",
        ),
        (
            Module::Reporting,
            "report",
            "wallet.v1.ReportService",
            "ListReports",
        ),
    ];
    for (module, schema, service, operation) in cases {
        let db = database(module, schema).await;
        let installation = Installation::new(&db, module);
        let _child = installation.start();
        let portal = Part::Edge(EdgePart::Portal);
        let at = (service, operation);
        // No module and no pass: nobody.
        let nobody = installation.ask(portal, None, at, &[]).await.unwrap();
        assert_eq!(nobody.status, 403, "{operation}");
        let pass = [("wallet-pass", "{}")];
        let person = installation.ask(portal, None, at, &pass).await.unwrap();
        assert_eq!(person.status, 401, "{operation}");
        assert_eq!(denied(&db, schema), "2", "{operation}");
    }
}

// Verifies: ARC-004, ARC-036, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn trust_support_and_reach_run_and_refuse_who_is_not_allowed() {
    let cases = [
        (
            Module::Trust,
            "trust",
            "wallet.v1.TrustService",
            "GetSecurityOverview",
        ),
        (
            Module::Support,
            "support",
            "wallet.v1.SupportService",
            "SearchHelp",
        ),
        (
            Module::Reach,
            "reach",
            "wallet.v1.ReachService",
            "GetPreferences",
        ),
    ];
    for (module, schema, service, operation) in cases {
        let db = database(module, schema).await;
        let installation = Installation::new(&db, module);
        let child = installation.start();
        let app = Part::Edge(EdgePart::Api);
        let at = (service, operation);
        let nobody = installation.ask(app, None, at, &[]).await.unwrap();
        assert_eq!(nobody.status, 403, "{operation}");
        let pass = [("wallet-pass", "{}")];
        let person = installation.ask(app, None, at, &pass).await.unwrap();
        assert_eq!(person.status, 401, "{operation}");
        // Stopped hard and started again: it serves and refuses as before.
        drop(child);
        let _again = installation.start();
        let still = installation.ask(app, None, at, &pass).await.unwrap();
        assert_eq!(still.status, 401, "{operation}");
        assert_eq!(denied(&db, schema), "3", "{operation}");
    }
}

// Verifies: ARC-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_with_the_user_of_another_module_or_an_unknown_module_does_not_start() {
    let db = database(Module::Trust, "trust").await;
    let installation = Installation::new(&db, Module::Trust);
    let file = installation.folder.join("service.conf");
    let good = std::fs::read_to_string(&file).unwrap();
    for wrong in [
        format!("{good}database.user = message\n"),
        good.replace("module = trust", "module = nothing"),
    ] {
        std::fs::write(&file, wrong).unwrap();
        let log = installation.folder.join("log");
        let out = std::fs::File::create(&log).unwrap();
        let mut child = installation.command();
        child.stdout(Stdio::null()).stderr(Stdio::from(out));
        let mut child = child.spawn().map(Running).unwrap();
        let mut ended = None;
        for _ in 0..600 {
            ended = child.0.try_wait().unwrap();
            if ended.is_some() || installation.ready() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(ended.is_some_and(|status| !status.success()));
    }
}

// Verifies: ARC-001.
#[test]
fn the_program_holds_only_the_crates_of_its_list() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "service-part",
            "-e",
            "normal",
            "--prefix",
            "none",
        ])
        .args(["--format", "{lib}"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    found.sort_unstable();
    found.dedup();
    let path = format!(
        "{}/../../../registers/parts/service.crates",
        env!("CARGO_MANIFEST_DIR")
    );
    let listed = std::fs::read_to_string(&path).unwrap_or_default();
    let listed: Vec<&str> = listed.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(
        found,
        listed,
        "the list {path} differs:\n{}",
        found.join("\n")
    );
}
