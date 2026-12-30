// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program end to end, as a real process against a real database: start, certificate, a
//! call by another part, refusals, records, traces, kill and stop.

#![allow(
    unreachable_pub,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::similar_names,
    clippy::format_collect,
    reason = "helpers shared between test files; a failed step stops the test; the test knows the shape of its data; small fixed numbers, and an overflow stops the test; the values are small and fixed; the test reads its surroundings and starts programs; the test starts programs and keeps its own state; the names follow the terms of the documents; short test texts are built"
)]

#[path = "../../../kit/program/tests/all/authority.rs"]
mod authority;

use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use authority::{Authority, NOW};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::ConfigEffect;
use configuration::MIGRATIONS;
use configuration::sign::{Cell, Content, Subject};
use kit_contract::Module;
use kit_ids::{CellId, ConfigVersionId, Instant, SystemClock};
use kit_program::applied::APPLIED_MIGRATION;
use kit_program::client::{self, Answer, CallFault, Request, Target};
use kit_program::tls::FolderSource;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, Home, PASS_MIGRATION, Part};
use kit_testdb::TestDb;
use proofs::Env;

const CELL: &str = "cel_01m8qedc00e008000000000001";
const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";
const AUTHOR: &str = "stf_01m8qedc00e008000000000019";
const SIGNERS: [(&str, u8); 2] = [
    ("stf_01m8qedc00e008000000000011", 11),
    ("stf_01m8qedc00e008000000000012", 12),
];
const AT: &str = "2026-01-01T00:00:00.000Z";
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const PACK: &str = include_str!("../../../../countries/xt/pack.json");
const SERVER: Part = Part::Own("staff", Module::Configuration);
const REPORTING: Part = Part::Own("staff", Module::Reporting);

fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn run(db: &TestDb, statements: &str) {
    db.psql("postgres", &["BEGIN", CAUSE, statements, "COMMIT"])
        .unwrap();
}

/// One active release, signed by two staff persons.
fn seed(db: &TestDb) {
    let release = "00000000-0000-7000-8000-000000000001";
    run(db, "SELECT kit.set_record_limit('config', 1000, 2000)");
    let institution =
        r#"{"legalName":"A","languages":["en"],"values":{"limits.level1.dayMax":40000}}"#;
    run(
        db,
        &format!(
            "INSERT INTO config.cell (institution, environment) VALUES ('{INSTITUTION}', 'test')"
        ),
    );
    run(
        db,
        &format!(
            "INSERT INTO config.release (id, title, reason, created_by) VALUES ('{release}', 'first', 'r', '{AUTHOR}')"
        ),
    );
    run(
        db,
        &format!(
            "INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (uuidv7(), '{release}', 'institution', 'default', 1, convert_to('{institution}', 'UTF8'), '{AUTHOR}', 'r')"
        ),
    );
    run(db, "UPDATE config.release SET state = 'checked'");
    run(
        db,
        &format!(
            "UPDATE config.release SET effect = 'loosens', change_id = uuidv7(), not_before = '{AT}'"
        ),
    );
    let found = db.ask(&format!(
        "SELECT encode(uuid_send(id), 'hex') || ' ' || encode(config.digest(id), 'hex') FROM config.release WHERE id = '{release}'"
    ));
    let (id, digest) = found.split_once(' ').unwrap();
    let id = u128::from_str_radix(id, 16).unwrap().to_be_bytes();
    let content = Subject::Release(Content {
        release: ConfigVersionId::from_bytes(id).unwrap().to_string(),
        digest: digest.to_owned(),
        not_before: Instant::parse(AT).unwrap(),
        effect: ConfigEffect::Loosens,
    });
    let cell = Cell {
        id: CellId::parse(CELL).unwrap(),
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    };
    for (signer, seed) in SIGNERS {
        let message = content.message(&cell, signer, Instant::parse(AT).unwrap());
        let signature = hex(pair(seed).sign(&message).as_ref());
        run(
            db,
            &format!(
                "INSERT INTO config.approval (release_id, change_id, digest, signer, key_id, signature, signed_at) SELECT id, change_id, config.digest(id), '{signer}', 'key1', '\\x{signature}', '{AT}' FROM config.release"
            ),
        );
    }
    for state in ["approved", "scheduled", "active"] {
        run(
            db,
            &format!("UPDATE config.release SET state = '{state}', effective_at = now()"),
        );
    }
}

/// Where the server of the test database listens.
fn database_address() -> String {
    let name = format!("wallet-testdb-{}", std::process::id());
    let out = Command::new("docker")
        .args(["port", &name, "5432/tcp"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().next().unwrap().to_owned()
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
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap()
}

struct Installation {
    folder: PathBuf,
    listen: SocketAddr,
    health: SocketAddr,
    authority: Authority,
}

impl Installation {
    fn new(db: &TestDb) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("installation");
        let authority = Authority::new();
        let own = authority.issue(&[&home(SERVER).identity(SERVER)], NOW);
        authority.folder(&folder.join("certificates"), &own);
        std::fs::create_dir_all(folder.join("keys")).unwrap();
        let line = pair(7);
        let of_line = hex(line.public_key().as_ref());
        let mut trust = format!("release-line {of_line}\nloosen-wait 60\n");
        for (signer, seed) in SIGNERS {
            let key = hex(pair(seed).public_key().as_ref());
            let _ = writeln!(trust, "staff {signer} key1 {key}");
        }
        std::fs::write(folder.join("keys/trust"), trust).unwrap();
        std::fs::write(folder.join("pack.json"), PACK).unwrap();
        let signature = hex(line.sign(PACK.as_bytes()).as_ref());
        std::fs::write(folder.join("pack.json.sig"), signature).unwrap();
        let (listen, health) = (free_port(), free_port());
        let database = database_address();
        let name = db.ask("SELECT current_database()");
        let at = folder.to_str().unwrap();
        let file = format!(
            "cell.id = {CELL}\ncell.environment = test\ncell.institution = {INSTITUTION}\n\
             server.listen = {listen}\nserver.health = {health}\nserver.shutdownGrace = 5s\n\
             database.address = {database}\ndatabase.name = {name}\ninstitution = ins_01m8qedc00e008000000000001\n\
             certificates.folder = {at}/certificates\nkeys.folder = {at}/keys\n\
             pack.file = {at}/pack.json\n"
        );
        std::fs::write(folder.join("staff.conf"), file).unwrap();
        Self {
            folder,
            listen,
            health,
            authority,
        }
    }

    fn start(&self) -> Running {
        let log = std::fs::File::create(self.folder.join("log")).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_staff-configuration"))
            .arg(self.folder.join("staff.conf"))
            .env_clear()
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .map(Running)
            .unwrap();
        for _ in 0..200 {
            if self.get("/readyz").starts_with("HTTP/1.1 200") {
                return child;
            }
            if child.0.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("not ready: {} {}", self.get("/readyz"), self.log());
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.folder.join("log")).unwrap()
    }

    fn get(&self, path: &str) -> String {
        let Ok(mut socket) = TcpStream::connect(self.health) else {
            return String::new();
        };
        drop(socket.set_read_timeout(Some(Duration::from_secs(5))));
        let mut answer = String::new();
        drop(socket.write_all(format!("GET {path} HTTP/1.1\r\nhost: a\r\n\r\n").as_bytes()));
        drop(socket.read_to_string(&mut answer));
        answer
    }

    async fn ask(&self, part: Part, claimed: Module, operation: &str) -> Result<Answer, CallFault> {
        let identity = self.authority.issue(&[&home(SERVER).identity(part)], NOW);
        let folder = self.folder.join(part.name().replace('/', "-"));
        let source = Arc::new(FolderSource::new(self.authority.folder(&folder, &identity)));
        let target = Target {
            part: SERVER,
            address: self.listen,
            service: "wallet.v1.ConfigService",
            boundaries: kit_flow::Boundaries::default(),
        };
        let request = Request {
            operation,
            module: Some(claimed),
            purpose: "report.RequestReport",
            body: b"{}",
            time: Duration::from_secs(10),
            headers: &[],
        };
        client::call(source, home(part), &target, request, Arc::new(SystemClock)).await
    }
}

fn status(child: &Child, field: &str) -> String {
    let status = std::fs::read_to_string(format!("/proc/{}/status", child.id())).unwrap();
    let line = status.lines().find(|line| line.starts_with(field)).unwrap();
    line.split_whitespace().nth(1).unwrap().to_owned()
}

// Verifies: ARC-020, ARC-041, ARC-042, ARC-043, ARC-081, ARC-084, SCR-041, ARC-004.
#[tokio::test(flavor = "multi_thread")]
async fn staff_serves_configuration_to_the_parts_of_the_table_only() {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let migrations: Vec<_> = kit.into_iter().chain(MIGRATIONS.iter().copied()).collect();
    let db = TestDb::new(&migrations).await;
    seed(&db);
    let installation = Installation::new(&db);
    let mut child = installation.start();
    assert_eq!(status(&child.0, "NoNewPrivs:"), "1");
    assert_eq!(status(&child.0, "Seccomp:"), "2");
    for set in ["CapEff:", "CapPrm:", "CapInh:", "CapAmb:"] {
        assert_eq!(status(&child.0, set), "0000000000000000", "{set}");
    }
    let answer = installation
        .ask(REPORTING, Module::Reporting, "ListVersions")
        .await;
    let answer = answer.unwrap_or_else(|fault| panic!("{fault}: {}", installation.log()));
    let body = String::from_utf8(answer.body).unwrap();
    assert_eq!(answer.status, 200, "{body}");
    assert!(body.contains("institution"), "{body}");
    // A part that the table does not name, a claim of another module, an operation not served.
    let pin = installation
        .ask(Part::Shared("pin"), Module::Reporting, "ListVersions")
        .await;
    assert!(pin.is_err(), "{pin:?}");
    let claim = installation
        .ask(REPORTING, Module::Configuration, "ListVersions")
        .await;
    assert_eq!(claim.unwrap().status, 403);
    let change = installation
        .ask(REPORTING, Module::Reporting, "Activate")
        .await;
    assert_eq!(change.unwrap().status, 403);
    let unknown = installation
        .ask(REPORTING, Module::Reporting, "DropEverything")
        .await;
    assert_ne!(unknown.unwrap().status, 200);
    let records = db.ask(
        "SELECT string_agg(kind, ' ' ORDER BY seq) FROM config.kit_records WHERE kind <> 'start'",
    );
    assert_eq!(
        records, "call signal denied signal denied signal",
        "{records}"
    );
    assert!(installation.log().contains("config.ListVersions"));
    // A kill at any moment: the next start serves what was stored.
    child.0.kill().unwrap();
    child.0.wait().unwrap();
    let mut child = installation.start();
    let again = installation
        .ask(REPORTING, Module::Reporting, "ListVersions")
        .await;
    assert_eq!(again.unwrap().status, 200);
    let pid = rustix::process::Pid::from_child(&child.0);
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    let ended = child.0.wait().unwrap();
    assert!(ended.success(), "{ended:?} {}", installation.log());
    refuses_a_wrong_configuration(&installation);
    refuses_an_unsigned_pack(&installation);
    refuses_other_migrations(&db, &installation);
}

/// A database whose applied migrations are not those of the program: no start.
fn refuses_other_migrations(db: &TestDb, installation: &Installation) {
    let file = installation.folder.join("staff.conf");
    run(
        db,
        "INSERT INTO kit.migrations (number, name, hash) VALUES (999, '0999_later', sha256('x'))",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_staff-configuration"))
        .arg(&file)
        .env_clear()
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("migrations: 999"), "{said}");
}

/// A pack that somebody has changed after the release line signed it: no start.
fn refuses_an_unsigned_pack(installation: &Installation) {
    let pack = installation.folder.join("pack.json");
    std::fs::write(&pack, format!("{PACK} ")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_staff-configuration"))
        .arg(installation.folder.join("staff.conf"))
        .env_clear()
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("the country pack"), "{said}");
    std::fs::write(&pack, PACK).unwrap();
}

fn refuses_a_wrong_configuration(installation: &Installation) {
    let file = installation.folder.join("staff.conf");
    let good = std::fs::read_to_string(&file).unwrap();
    for (added, expected) in [
        ("database.password = hunter2-secret", "unknown setting"),
        ("cell.id = hunter2-secret", "more than once"),
    ] {
        std::fs::write(&file, format!("{good}{added}\n")).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_staff-configuration"))
            .arg(&file)
            .env_clear()
            .output()
            .unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && said.contains(expected), "{said}");
        assert!(!said.contains("hunter2"), "{said}");
    }
    std::fs::write(&file, good).unwrap();
}

// Verifies: ARC-001.
#[test]
fn each_program_holds_only_the_crates_of_its_list() {
    let (package, list) = ("staff-part", "staff-configuration");
    {
        let out = Command::new(env!("CARGO"))
            .args([
                "tree", "-p", package, "-e", "normal", "--prefix", "none", "--format", "{lib}",
            ])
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
            "{}/../../../registers/parts/{list}.crates",
            env!("CARGO_MANIFEST_DIR")
        );
        let listed = std::fs::read_to_string(&path).unwrap_or_default();
        let listed: Vec<&str> = listed.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(
            found,
            listed,
            "the list {path} differs; found:\n{}",
            found.join("\n")
        );
    }
}
