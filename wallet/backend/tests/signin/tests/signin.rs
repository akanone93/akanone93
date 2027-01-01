// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The question whether a code may leave, across real programs: `wallet-watch`,
//! `wallet-connector` with its signed release, the simulator `connector-sample`, and the
//! request and the reading of `wallet-identity` itself.
#![allow(
    unreachable_pub,
    dead_code,
    missing_docs,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::format_collect,
    reason = "a failed step stops the test; the test reads its surroundings and starts programs"
)]

// The harness holds this module too and does not hand out its way to a second authority.
#[expect(
    clippy::duplicate_mod,
    reason = "a second authority, of a foreign issuer"
)]
#[path = "../../../kit/program/tests/all/authority.rs"]
mod authority;
#[path = "../../../parts/people/tests/harness/mod.rs"]
mod harness;
#[expect(clippy::duplicate_mod, reason = "it writes certificates of its own")]
#[path = "../../../kit/partner/tests/rig/mod.rs"]
mod rig;
#[path = "../../../parts/identity/src/sim.rs"]
mod sim;
#[path = "../../../parts/people/tests/harness/watch.rs"]
mod watch;

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant as Timer};

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::hmac;
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::sign::{Cell, Content, Member, digest_of};
use configuration::{
    ConfigDocument, ConfigEffect, ConfigReleaseEvidence, ConfigReleaseMember, ConfigSignature,
    ConfigSnapshot, WatchSnapshotsResponse,
};
use harness::{CAUSE, CELL, Installation, NOW, Running, free_port, home};
use kit_contract::{Base64, Code, Hash, Module, PersonalText, Wire as _};
use kit_ids::{Clock as _, Instant, SystemClock, SystemRandom};
use kit_program::applied::APPLIED_MIGRATION;
use kit_program::client::{self, Request, Target};
use kit_program::tls::FolderSource;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION, Part};
use kit_testdb::TestDb;
use serde_json::{Value, json};

const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";
const RELEASE: &str = "cfg_01m8qedc00e008000000000001";
const AUTHOR: &str = "stf_01jv000000e00800000000000d";
const SIGNERS: [(&str, u8); 2] = [
    ("stf_01jv000000e00800000000000b", 12),
    ("stf_01jv000000e00800000000000c", 13),
];
const LINE: u8 = 14;
const SAMPLE: Part = Part::Shared("connector-sample");

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let pool = (0..3).fold(0_u32, |pool, at| {
            (pool << 8) | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for at in 0..4 {
            let sign = SIGNS[(pool >> (18 - 6 * at) & 63) as usize];
            out.push(if at <= chunk.len() {
                char::from(sign)
            } else {
                '='
            });
        }
    }
    out
}

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

/// The program of a package, built as it is delivered.
fn built(package: &str, binary: &str) -> &'static str {
    // The directory of the workspace itself, so that nothing is built twice.
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--offline",
            "-p",
            package,
            "--target-dir",
        ])
        .arg(target)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(status.success());
    let path = target.join("debug").join(binary);
    Box::leak(path.to_str().unwrap().to_owned().into_boxed_str())
}

async fn database() -> TestDb {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit
        .into_iter()
        .chain(connectors::MIGRATIONS.iter().copied())
        .collect();
    let db = TestDb::new(&all).await;
    let limit = "SELECT kit.set_record_limit('connector', 1000, 2000)";
    db.psql("postgres", &["BEGIN", CAUSE, limit, "COMMIT"])
        .unwrap();
    db
}

/// The simulator with its own certificate, settings and outbox.
struct Sample {
    binary: &'static str,
    folder: PathBuf,
    listen: SocketAddr,
}

impl Sample {
    /// With the certificate that stands in `folder/certificates`.
    fn new(folder: PathBuf, listen: SocketAddr) -> Self {
        let at = folder.to_str().unwrap();
        let settings = format!(
            "cell.id = {CELL}\ncell.environment = test\nserver.listen = {listen}\n\
             certificates.folder = {at}/certificates\noutbox.folder = {at}\n"
        );
        std::fs::write(folder.join("sample.conf"), settings).unwrap();
        Self {
            binary: built("connector-sample", "connector-sample"),
            folder,
            listen,
        }
    }

    fn start(&self) -> Running {
        let log = std::fs::File::create(self.folder.join("log")).unwrap();
        let child = Command::new(self.binary)
            .arg(self.folder.join("sample.conf"))
            .env_clear()
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .unwrap();
        let running = Running(child);
        for _ in 0..200 {
            if TcpStream::connect(self.listen).is_ok() {
                return running;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = std::fs::read_to_string(self.folder.join("log")).unwrap();
        panic!("no simulator: {log}");
    }
}

/// The signed document of the connector of the simulator.
fn document(build: &[u8]) -> Value {
    let program = home(SAMPLE).identity(SAMPLE);
    let build = hex(build);
    let operation = |name: &str, purpose: &str| {
        json!({"name": name, "way": "call", "value": false, "purposes": [purpose],
            "largest_amounts": [], "per_minute": {"number": 1000, "amounts": []},
            "timeout": "3 s", "not_found_after": "1 min", "kept_for": "30 d",
            "expected_duration": "1 s", "enquiry": "supported", "messages": [{}]})
    };
    json!({
        "connector_id": "sample", "types": ["sim_status", "message_delivery"], "use": "active",
        "program": program, "gate": format!("{program}-gate"), "version": "1.0.0", "build_id": build,
        "manifest": {
            "name": "connector-sample-simulator", "version": "1.0.0", "build_id": build,
            "contract_version": "1.0", "simulator": true,
            "settings_schema": {"type": "object", "properties": {}},
            "addresses": [{"name": "none", "host": "sample.example.org", "port": 443,
                "transport": "https", "private": false}],
            "credentials": [{"name": "simulated", "format": "none"}],
            "types": [
                {"type": "sim_status", "operations": [operation("GetSimStatus", "sim_check")],
                    "callbacks": [], "files": []},
                {"type": "message_delivery", "operations": [operation("Send", "sign_in")],
                    "callbacks": [], "files": []},
            ],
        },
        "settings": {}, "files": [], "translations": [], "hours": [],
    })
}

/// The release file as `config.WatchSnapshots` answers, signed by the two persons of
/// `signers`.
fn release(documents: &[(&str, &Value)], signers: [(&str, u8); 2]) -> Vec<u8> {
    let at = Instant::from_unix_millis(SystemClock.now().unix_millis() - 10_000).unwrap();
    let members: Vec<Member> = documents
        .iter()
        .map(|(name, document)| Member {
            kind: "connectors".to_owned(),
            name: (*name).to_owned(),
            number: 1,
            content: configuration::json::canonical(document).into_bytes(),
            author: AUTHOR.to_owned(),
        })
        .collect();
    let signed = Content {
        release: RELEASE.to_owned(),
        digest: digest_of(&members),
        not_before: at,
        effect: ConfigEffect::Loosens,
    };
    let cell = Cell {
        id: CELL.parse().unwrap(),
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    };
    let signatures = signers.map(|(who, seed)| ConfigSignature {
        signer_id: who.parse().unwrap(),
        key_id: Code::parse("k1").unwrap(),
        signature: Base64::parse(&base64(
            pair(seed).sign(&signed.message(&cell, who, at)).as_ref(),
        ))
        .unwrap(),
        signed_at: at,
    });
    let sum = |m: &Member| Hash::parse(&hex(digest(&SHA256, &m.content).as_ref())).unwrap();
    let kind = Code::parse("connectors").unwrap();
    let document = |m: &Member| ConfigDocument {
        version_id: RELEASE.parse().unwrap(),
        kind: kind.clone(),
        name: Code::parse(&m.name).unwrap(),
        number: 1,
        schema_version: 1,
        content: Base64::parse(&base64(&m.content)).unwrap(),
        content_hash: sum(m),
    };
    let member = |m: &Member| ConfigReleaseMember {
        kind: kind.clone(),
        name: Code::parse(&m.name).unwrap(),
        number: 1,
        author_id: AUTHOR.parse().unwrap(),
    };
    let answer = WatchSnapshotsResponse {
        snapshots: vec![ConfigSnapshot {
            number: 1,
            created_at: at,
            documents: members.iter().map(document).collect(),
            evidence: vec![ConfigReleaseEvidence {
                release_id: RELEASE.parse().unwrap(),
                cell_id: CELL.parse().unwrap(),
                change_id: "chg_01jv000000e00800000000000d".parse().unwrap(),
                signatures: signatures.to_vec(),
                content_hashes: members.iter().map(sum).collect(),
                effective_at: at,
                effect: ConfigEffect::Loosens,
                not_before: at,
                preparer_id: AUTHOR.parse().unwrap(),
                members: members.iter().map(member).collect(),
            }],
        }],
        switches: Vec::new(),
    };
    answer.write().to_string().into_bytes()
}

/// Writes the release, the signature of the release line with `line`, and the trust file.
fn files(installation: &Installation, release: &[u8], line: u8) {
    let folder = &installation.folder;
    std::fs::write(folder.join("release.json"), release).unwrap();
    let signature = pair(line).sign(release);
    std::fs::write(folder.join("release.json.sig"), hex(signature.as_ref())).unwrap();
    let mut trust = format!(
        "release-line {}\nloosen-wait 0\n",
        hex(pair(LINE).public_key().as_ref())
    );
    for (who, seed) in SIGNERS {
        let key = hex(pair(seed).public_key().as_ref());
        std::fmt::Write::write_fmt(&mut trust, format_args!("staff {who} k1 {key}\n")).unwrap();
    }
    std::fs::write(folder.join("keys/trust"), trust).unwrap();
}

/// The settings and keys of `wallet-connector`.
fn connector(db: &TestDb, programs: &str) -> Installation {
    let binary = built("connector-part", "wallet-connector");
    let installation = Installation::new(db, Module::Connectors, binary);
    let folder = &installation.folder;
    let file = folder.join("people.conf");
    let settings = std::fs::read_to_string(&file).unwrap();
    let at = folder.to_str().unwrap();
    let settings: String = settings
        .lines()
        .filter(|line| !line.starts_with("consent."))
        .map(|line| format!("{line}\n"))
        .chain([format!(
            "cell.institution = {INSTITUTION}\nrelease.file = {at}/release.json\n\
             programs = {programs}\n"
        )])
        .collect();
    std::fs::write(&file, settings).unwrap();
    let keys = folder.join("keys");
    for name in ["content", "connector-content"] {
        std::fs::write(keys.join(name), "07".repeat(32)).unwrap();
    }
    let rules = "connector.CallDirect identity identity.SendCode 1000 class,contentParts\n";
    std::fs::write(keys.join("purposes"), format!("instances 1\n{rules}")).unwrap();
    installation
}

/// `wallet-identity` as far as it asks: its certificate, its request and its reading.
struct Identity {
    source: Arc<FolderSource>,
    target: Target,
    check: sim::SimCheck,
}

impl Identity {
    fn new(installation: &Installation) -> Self {
        let part = Part::home(Module::Identity).unwrap();
        let server = Part::home(Module::Connectors).unwrap();
        let own = installation
            .authority
            .issue(&[&home(server).identity(part)], NOW);
        let folder = installation.folder.join("identity");
        let folder = installation.authority.folder(&folder, &own);
        let keys = installation.folder.join("keys");
        Self {
            source: Arc::new(FolderSource::new(folder)),
            target: Target {
                part: server,
                address: installation.listen,
                service: "wallet.v1.ConnectorService",
                boundaries: kit_flow::Boundaries::default(),
            },
            check: sim::SimCheck::load(&keys, "sample", Arc::new(SystemRandom)).unwrap(),
        }
    }

    /// The body of a `200`; nothing for every other end of the call.
    async fn call(&self, body: &[u8], key: &str) -> Option<Vec<u8>> {
        let part = Part::home(Module::Identity).unwrap();
        let request = Request {
            operation: "CallDirect",
            module: Some(Module::Identity),
            purpose: "identity.SendCode",
            body,
            time: Duration::from_secs(5),
            headers: &[("wallet-key", key)],
        };
        let clock = Arc::new(SystemClock);
        let answer = client::call(
            self.source.clone(),
            home(part),
            &self.target,
            request,
            clock,
        );
        let answer = answer.await;
        let answer = answer.ok()?;
        (answer.status == 200).then_some(answer.body)
    }

    /// Hands an SMS to a connector.
    async fn send(&self, connector: &str, key: &str, content: &Value) -> Option<Value> {
        let content = content.to_string();
        let tag = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, &[7; 32]),
            content.as_bytes(),
        );
        let body = json!({"connectorId": connector, "operation": "Send", "requestKey": key,
            "contentHash": hex(tag.as_ref()), "purpose": "sign_in", "contentParts": [content]});
        let answer = self.call(body.to_string().as_bytes(), key).await?;
        serde_json::from_slice(&answer).ok()
    }

    /// Whether a code may leave for this number: the rule of `identity` with its settings.
    async fn may_send(&self, number: &str) -> bool {
        let (body, key) = self
            .check
            .request(&PersonalText::new(number.to_owned()))
            .unwrap();
        let settings = identity::Settings::default();
        let Some(body) = self.call(&body, key.as_str()).await else {
            return !settings.sim_answer_needed;
        };
        let now = SystemClock.now();
        let Some(found) = sim::read(&body, now) else {
            return !settings.sim_answer_needed;
        };
        let window = settings.sim_change_window.as_millis() as i64;
        found
            .changed_at
            .is_none_or(|at| now.unix_millis() - at.unix_millis() >= window)
    }

    /// The number as soon as the connector can be called again.
    async fn open(&self) {
        let started = Timer::now();
        while !self.may_send(UNCHANGED).await {
            assert!(started.elapsed() < Duration::from_secs(20), "not open");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

const UNCHANGED: &str = "+99950100200";
const YESTERDAY: &str = "+99950109921";
const NO_ANSWER: &str = "+99950109902";

fn build_of(binary: &str) -> Vec<u8> {
    let own = std::fs::read(binary).unwrap();
    digest(&SHA256, &own).as_ref().to_vec()
}

// Verifies: CNX-001, CNX-003, IDN-023.
// Example: IDN-023/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_answer_of_a_connector_program_decides_whether_a_code_may_leave() {
    let db = database().await;
    let listen = free_port();
    let installation = connector(&db, &format!("sample={listen}"));
    let name = home(SAMPLE).identity(SAMPLE);
    let folder = installation.folder.join("sample");
    let own = installation.authority.issue(&[&name], NOW);
    let certificates = folder.join("certificates");
    installation.authority.folder(&certificates, &own);
    let sample = Sample::new(folder.clone(), listen);
    // The folder outlives a run; the outbox of this one starts empty.
    drop(std::fs::remove_file(folder.join("outbox")));
    let document = document(&build_of(sample.binary));
    files(
        &installation,
        &release(&[("sample", &document)], SIGNERS),
        LINE,
    );
    let simulator = sample.start();
    let _watch = watch::start(&db, &installation);
    let running = installation.start();
    let identity = Identity::new(&installation);

    identity.open().await;
    assert!(!identity.may_send(YESTERDAY).await, "changed yesterday");
    assert!(identity.may_send(UNCHANGED).await);
    assert!(!identity.may_send(NO_ANSWER).await, "no answer");
    assert!(identity.may_send(UNCHANGED).await);
    // Not in use, not known, and the answer to another request.
    for number in ["+99950109922", "+99950109923", "+99950109924"] {
        assert!(!identity.may_send(number).await, "{number}");
    }
    assert!(identity.may_send(UNCHANGED).await);

    // An SMS goes the same way and reaches the outbox of the simulator alone.
    let content = json!({"message_id": "msg_1", "to": UNCHANGED, "text": "424242"});
    let key = "00000000-0000-7000-8000-000000000001";
    for _ in 0..2 {
        let answer = identity.send("sample", key, &content).await.unwrap();
        assert_eq!(answer["class"], "CONNECTOR_ANSWER_CLASS_DONE");
    }
    let outbox = std::fs::read_to_string(folder.join("outbox")).unwrap();
    assert_eq!(outbox.lines().count(), 1, "{outbox}");

    // `wallet-connector` is away for the time of the question; it takes its release again.
    drop(running);
    assert!(!identity.may_send(UNCHANGED).await, "the part is away");
    let _running = installation.start();
    identity.open().await;

    // A program with the name of the simulator and a key that the cell did not certify.
    drop(simulator);
    let foreign = authority::Authority::new();
    let impostor_folder = installation.folder.join("impostor");
    let trusted = std::fs::read(certificates.join("authority.pem")).unwrap();
    let theirs = foreign.folder(
        &impostor_folder.join("certificates"),
        &foreign.issue(&[&name], authority::NOW),
    );
    std::fs::write(theirs.join("authority.pem"), trusted).unwrap();
    let other = Sample::new(impostor_folder, listen);
    let impostor = other.start();
    for _ in 0..3 {
        assert!(!identity.may_send(UNCHANGED).await, "an impostor");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    drop(impostor);
    let _simulator = sample.start();
    identity.open().await;

    watch::stop(&db, 1, "connector:sample", "lost");
    let ordered = Timer::now();
    while identity.may_send(UNCHANGED).await {
        assert!(ordered.elapsed() < Duration::from_secs(10), "never stopped");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let taken = ordered.elapsed();
    // Measured from the row in the database of the watch: the programs ask it every second,
    // and act within one more (`CNX-038` from the arrival at the part is not measured).
    assert!(taken <= Duration::from_secs(2), "stopped after {taken:?}");
    assert!(!identity.may_send(UNCHANGED).await);
}

/// The signed document of a gateway for SMS: no simulator, with a program and a gate of its own.
fn sms_document(build: &[u8]) -> Value {
    // The packages of the workspace share one version.
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    let build = hex(build);
    let operation = |name: &str| {
        json!({"name": name, "way": "call", "value": false, "purposes": ["sign_in"],
            "largest_amounts": [], "per_minute": {"number": 1000, "amounts": []},
            "timeout": "3 s", "not_found_after": "1 min", "kept_for": "30 d",
            "expected_duration": "1 s", "enquiry": "supported", "messages": [{}]})
    };
    json!({
        "connector_id": "sms", "types": ["message_delivery"], "use": "active",
        "program": rig::home("connector-sms").identity(Part::Shared("connector-sms")),
        "gate": rig::home("connector-sms").identity(Part::Shared("gate-sms")),
        "version": VERSION, "build_id": build,
        "manifest": {
            "name": "connector-sms-http", "version": VERSION, "build_id": build,
            "contract_version": "1.0", "simulator": false,
            "settings_schema": {"type": "object", "properties": {}},
            "addresses": [{"name": "main", "host": "sms.example.org", "port": 443,
                "transport": "https", "private": false}],
            "credentials": [{"name": "token", "format": "bearer"}],
            "types": [{"type": "message_delivery",
                "operations": [operation("Send"), operation("GetStatus")],
                "callbacks": [], "files": []}],
        },
        "settings": {}, "files": [], "translations": [], "hours": [],
    })
}

// Verifies: CNX-001, CNX-002, CNX-013, CNX-020.
#[tokio::test(flavor = "multi_thread")]
async fn two_connectors_work_beside_each_other_and_an_unclear_answer_is_asked_about() {
    let db = database().await;
    let (here, there) = (free_port(), free_port());
    let installation = connector(&db, &format!("sample={here} sms={there}"));
    let name = home(SAMPLE).identity(SAMPLE);
    let certified = |folder: &Path, name: &str| {
        let own = installation.authority.issue(&[name], NOW);
        installation.authority.folder(folder, &own)
    };
    let folder = installation.folder.join("sample");
    certified(&folder.join("certificates"), &name);
    let sample = Sample::new(folder.clone(), here);
    drop(std::fs::remove_file(folder.join("outbox")));

    // The gateway takes the message `lost` and its answer never arrives.
    let outside: rig::Outside = Box::new(|operation, body| {
        let asked: Value = serde_json::from_slice(body).unwrap();
        if operation == "Send" && asked["text"] == "lost" {
            return Err(json!({"written": true}));
        }
        let said = json!({"id": asked["id"], "state": "queued", "message": "G-1", "parts": 1});
        Ok((200, said.to_string().into_bytes()))
    });
    let sms = installation.folder.join("sms");
    let names = ["gate-sms", "connector-sms"];
    let [gate, program] = names.map(|name| {
        certified(
            &sms.join(name),
            &rig::home(name).identity(Part::Shared(name)),
        )
    });
    let (gate, address) = rig::Gate::open(gate, names, outside).await;
    let binary = built("connector-sms-http", "connector-sms-http");
    let settings = format!(
        "cell.id = {CELL}\ncell.environment = test\nconnector.id = sms\nserver.listen = {there}\n\
         gate.address = {address}\ncertificates.folder = {}\n",
        program.display()
    );
    std::fs::write(sms.join("conf"), settings).unwrap();
    let log = std::fs::File::create(sms.join("log")).unwrap();
    let mut command = Command::new(binary);
    command
        .arg(sms.join("conf"))
        .env_clear()
        .stdout(Stdio::null())
        .stderr(Stdio::from(log));
    let _program = command.spawn().map(Running).unwrap();

    let first = document(&build_of(sample.binary));
    let second = sms_document(&build_of(binary));
    let content = configuration::json::canonical(&second);
    let sum = digest(&SHA256, content.as_bytes());
    let now = SystemClock.now().to_string();
    *gate.state.lock().unwrap() = json!({"registrationDigest": base64(sum.as_ref()),
        "version": "1.0.0", "connectionsOpen": 1, "connectionsExpected": 1,
        "credentials": [{"name": "token", "format": "bearer", "fingerprint": "ab:cd",
            "state": "GATE_CREDENTIAL_STATE_CURRENT", "testedAt": now}]});
    let release = release(&[("sample", &first), ("sms", &second)], SIGNERS);
    files(&installation, &release, LINE);
    let _watch = watch::start(&db, &installation);
    let _running = installation.start();
    let identity = Identity::new(&installation);

    // The simulator is away: the other connector opens all the same.
    let until = Instant::from_unix_millis(SystemClock.now().unix_millis() + 60_000).unwrap();
    let content = |text: &str| {
        json!({"message_id": "msg_1", "channel": "sms", "to": "+12025550123", "text": text,
            "data": [], "priority": "high", "valid_until": until.to_string(),
            "contains_code": true})
    };
    let key = |number: u32| format!("00000000-0000-7000-8000-0000000001{number:02}");
    let started = Timer::now();
    let mut number = 0;
    loop {
        let answer = identity.send("sms", &key(number), &content("first")).await;
        if answer.is_some_and(|a| a["class"] == "CONNECTOR_ANSWER_CLASS_DONE") {
            break;
        }
        number += 1;
        let log = || std::fs::read_to_string(installation.folder.join("log")).unwrap();
        assert!(started.elapsed() < Duration::from_secs(20), "{}", log());
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let heard = gate.heard();
    assert_eq!(heard.len(), 1, "one message for one request: {heard:?}");

    let answer = identity.send("sms", &key(90), &content("lost")).await;
    assert!(
        answer.is_none_or(|a| a["class"] != "CONNECTOR_ANSWER_CLASS_DONE"),
        "nobody knows"
    );
    let sent = gate.heard();
    let again = sent.iter().filter(|one| one["operation"] == "Send");
    assert_eq!(again.count(), 1, "never sent again: {sent:?}");
    // The job of the program asks the gateway by itself what became of the message.
    let settled = "SELECT count(*) FROM connector.call WHERE state = 'done' \
        AND result_evidence = 'enquiry' AND enquiries > 0 AND attempts = 1";
    let started = Timer::now();
    while db.ask(settled) != "1" {
        let log = || std::fs::read_to_string(installation.folder.join("log")).unwrap();
        assert!(started.elapsed() < Duration::from_secs(40), "{}", log());
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    let _simulator = sample.start();
    identity.open().await;
    assert!(
        !folder.join("outbox").exists() || {
            let outbox = std::fs::read_to_string(folder.join("outbox")).unwrap();
            outbox.is_empty()
        }
    );
}

/// The end of a start that must not succeed, with what the program said.
fn refused(installation: &Installation) -> String {
    let log = installation.folder.join("log");
    let mut command = installation.command();
    command
        .stdout(Stdio::null())
        .stderr(Stdio::from(std::fs::File::create(&log).unwrap()));
    let mut child = command.spawn().map(Running).unwrap();
    for _ in 0..200 {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(!status.success());
            return std::fs::read_to_string(log).unwrap();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the program started");
}

// Verifies: CNX-001.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_that_is_not_signed_or_a_simulator_in_live_starts_nothing() {
    let db = database().await;
    let installation = connector(&db, &format!("sample={}", free_port()));
    let good = release(&[("sample", &document(&[1; 32]))], SIGNERS);
    let stranger = [SIGNERS[0], (SIGNERS[1].0, 99)];
    let unsigned = "keys: the release of the connectors";

    files(&installation, &good, 99);
    assert!(refused(&installation).contains(unsigned), "another line");
    files(
        &installation,
        &release(&[("sample", &document(&[1; 32]))], stranger),
        LINE,
    );
    assert!(refused(&installation).contains(unsigned), "another person");
    files(&installation, &good, LINE);
    let file = installation.folder.join("release.json");
    let changed = String::from_utf8(good.clone()).unwrap() + " ";
    std::fs::write(&file, changed).unwrap();
    assert!(refused(&installation).contains(unsigned), "changed after");
    // A connector without an address, and a program under the name of another.
    let mut other = document(&[1; 32]);
    other["program"] = "spiffe://x/y".into();
    files(
        &installation,
        &release(&[("sample", &other)], SIGNERS),
        LINE,
    );
    assert!(refused(&installation).contains("the names of a program"));
    let second = sms_document(&[1; 32]);
    let two = release(
        &[("sample", &document(&[1; 32])), ("sms", &second)],
        SIGNERS,
    );
    files(&installation, &two, LINE);
    assert!(refused(&installation).contains("an address for each connector"));
    std::fs::remove_file(installation.folder.join("release.json.sig")).unwrap();
    // The sandbox may refuse before the release is read: it is no start either way.
    refused(&installation);

    // The same signed simulator in a cell of `live`: the release is of another environment
    // and the manifest calls it a simulator.
    files(&installation, &good, LINE);
    let conf = installation.folder.join("people.conf");
    let settings = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(
        &conf,
        settings.replace("environment = test", "environment = live"),
    )
    .unwrap();
    refused(&installation);
}
