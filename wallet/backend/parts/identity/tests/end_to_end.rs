// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists with real programs: `identity` and `staff` serve their modules and make the
//! lists, a part of `service` takes both over TLS. A session that ends is refused by the next
//! call within 5 s. The session itself is made in the database, and the test signs its token
//! with the listed key: the parts that a sign-in asks are not reachable yet. For the same
//! reason `messages` refuses a person for the level (403) and `identity` cannot ask the stop
//! orders (503): both say that the pass was taken, and 401 that it no longer is.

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
    clippy::too_many_lines,
    clippy::format_collect,
    reason = "helpers shared between test files; a failed step stops the test; the test knows the shape of its data; small fixed numbers, and an overflow stops the test; the values are small and fixed; the test reads its surroundings and starts programs; the test starts programs and keeps its own state; the names follow the terms of the documents; one case is told in one place; short test texts are built"
)]

// `messages` starts only with a release, as `service` tests it.
#[expect(dead_code, reason = "the harness of another part, not used in full")]
#[path = "../../service/tests/harness/configured.rs"]
mod configured;
// The harness of `people` and its watch; this test starts its programs itself.
#[expect(dead_code, reason = "the harness of another part, not used in full")]
#[path = "../../people/tests/harness/mod.rs"]
mod harness;
#[expect(
    dead_code,
    reason = "the start for the harness of `people` is not used"
)]
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant as Timer};

use configured::Configured;
use harness::{Authority, NOW, authority};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_contract::Module;
use kit_flow::Boundaries;
use kit_ids::{CellId, PartyId, SessionId, StaffId, SystemClock};
use kit_program::applied::APPLIED_MIGRATION;
use kit_program::client::{self, Request, Target};
use kit_program::tls::FolderSource;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, EdgePart, Home, PASS_MIGRATION, Part, signed_bytes};
use kit_testdb::{LIMITS, TestDb};
use proofs::{
    Algorithm, Channel, Common, Draft, Env, Role, Session, SignInWay, StaffSession, Word,
};

const CELL: &str = "cel_01m8qedc00e008000000000001";
const PERSON: &str = "pty_01jv000000e00800000000000j";
const SESSION: &str = "ses_01jv000000e00800000000000d";
const STAFF: &str = "stf_01jv000000e00800000000000b";
const STAFF_SESSION: &str = "ses_01jv000000e00800000000000e";
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

fn url(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let pool = (0..3).fold(0_u32, |pool, at| {
            (pool << 8) | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for at in 0..=chunk.len() {
            out.push(char::from(SIGNS[(pool >> (18 - 6 * at) & 63) as usize]));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn word<T: Word>(text: &str) -> T {
    T::read(text).unwrap()
}

fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part,
    }
}

fn part(module: Module) -> Part {
    Part::home(module).unwrap()
}

struct Signer {
    pair: EcdsaKeyPair,
    document: Vec<u8>,
}

impl Signer {
    fn new() -> Self {
        let random = SystemRandom::new();
        let document =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random).unwrap();
        let document = document.as_ref().to_vec();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &document).unwrap();
        Self { pair, document }
    }

    fn public(&self) -> Vec<u8> {
        self.pair.public_key().as_ref().to_vec()
    }

    fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signature = self.pair.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().to_vec()
    }
}

/// A program, killed with its test also when the test fails.
struct Running(Child, SocketAddr);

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

fn ready(health: SocketAddr) -> bool {
    let Ok(mut socket) = TcpStream::connect(health) else {
        return false;
    };
    drop(socket.set_read_timeout(Some(Duration::from_secs(5))));
    let mut answer = String::new();
    drop(socket.write_all(b"GET /readyz HTTP/1.1\r\nhost: a\r\n\r\n"));
    drop(socket.read_to_string(&mut answer));
    answer.starts_with("HTTP/1.1 200")
}

struct Cell {
    db: TestDb,
    folder: PathBuf,
    database: String,
    authority: Authority,
}

impl Cell {
    fn keys(&self, part: Part) -> PathBuf {
        self.folder.join(part.name().replace('/', "-")).join("keys")
    }

    /// Writes the folders of one program and starts it.
    fn start(&self, program: &Path, part: Part, files: &[(&str, Vec<u8>)], more: &str) -> Running {
        let folder = self.folder.join(part.name().replace('/', "-"));
        std::fs::create_dir_all(self.keys(part)).unwrap();
        for (name, content) in files {
            std::fs::write(self.keys(part).join(name), content).unwrap();
        }
        let own = self.authority.issue(&[&home(part).identity(part)], NOW);
        self.authority.folder(&folder.join("certificates"), &own);
        let (listen, health) = (free_port(), free_port());
        let at = folder.to_str().unwrap();
        let file = format!(
            "cell.id = {CELL}\ncell.environment = test\nserver.listen = {listen}\n\
             server.health = {health}\nserver.shutdownGrace = 5s\n\
             database.address = {}\ndatabase.name = {}\n\
             institution = ins_01m8qedc00e008000000000001\n\
             certificates.folder = {at}/certificates\nkeys.folder = {at}/keys\n{more}",
            self.database,
            self.db.ask("SELECT current_database()")
        );
        std::fs::write(folder.join("program.conf"), file).unwrap();
        let log = std::fs::File::create(folder.join("log")).unwrap();
        let mut child = Command::new(program)
            .arg(folder.join("program.conf"))
            .env_clear()
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .unwrap();
        for _ in 0..200 {
            if ready(health) {
                return Running(child, listen);
            }
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = std::fs::read_to_string(folder.join("log")).unwrap();
        panic!("{} not ready: {log}", part.name());
    }

    /// One call of a person or of staff, brought by an edge.
    async fn call(
        &self,
        to: (&Running, Part),
        service: &'static str,
        name: &str,
        pass: &str,
    ) -> u16 {
        let body: &[u8] = match name {
            "EndSession" => br#"{"sessionId":"ses_01jv000000e00800000000000e"}"#,
            _ => b"{}",
        };
        self.send(to, service, name, pass, body).await.0
    }

    /// [`Cell::call`] with this content.
    async fn send(
        &self,
        to: (&Running, Part),
        service: &'static str,
        name: &str,
        pass: &str,
        body: &[u8],
    ) -> (u16, String) {
        static KEYS: AtomicU32 = AtomicU32::new(1);
        // Staff reach their module through the portal; the app through `api`.
        let edge = if to.1 == part(Module::Staff) {
            EdgePart::Portal
        } else {
            EdgePart::Api
        };
        let api = Part::Edge(edge);
        let identity = self.authority.issue(&[&home(to.1).identity(api)], NOW);
        let source = Arc::new(FolderSource::new(
            self.authority.folder(&self.folder.join("api"), &identity),
        ));
        let target = Target {
            part: to.1,
            address: to.0.1,
            service,
            boundaries: Boundaries::default(),
        };
        let key = format!(
            "01890000-0000-7000-8000-{:012}",
            KEYS.fetch_add(1, Ordering::SeqCst)
        );
        let headers = [("wallet-pass", pass), ("wallet-key", key.as_str())];
        let request = Request {
            operation: name,
            module: None,
            purpose: "",
            body,
            time: Duration::from_secs(10),
            headers: &headers,
        };
        let answer = client::call(source, home(api), &target, request, Arc::new(SystemClock));
        let answer = answer.await.unwrap();
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        (answer.status, text)
    }
}

/// The keys of one person: what signs the tokens and the key of the phone or browser.
struct Person<'a> {
    token_key: &'a Signer,
    own: Signer,
}

impl Person<'_> {
    /// A new token and pass for one operation, for every part of the test.
    fn pass(&self, staff: bool, op: &str, content: &[u8]) -> String {
        static NONCE: AtomicU32 = AtomicU32::new(1);
        let now = kit_ids::Clock::now(&SystemClock)
            .unix_millis()
            .cast_unsigned();
        let iat = proofs::Instant::from_millis(now).unwrap();
        let owner = part(if staff {
            Module::Staff
        } else {
            Module::Identity
        });
        let audience = [owner, part(Module::Messages), part(Module::Parties)];
        let common = Common {
            iss: word(&home(owner).identity(owner)),
            aud: audience.map(|to| word(&home(to).identity(to))).to_vec(),
            cell: word(CELL),
            env: Env::Test,
            iat,
            exp: proofs::Instant::from_millis(now + 300_000).unwrap(),
            jti: word("token-jti-1"),
        };
        let bound = proofs::PersonKey::new(&self.own.public())
            .unwrap()
            .thumbprint();
        let token = if staff {
            let body = StaffSession {
                subject: word(STAFF),
                session: word(STAFF_SESSION),
                key: bound,
            };
            let name = word("staff-1");
            let draft =
                Draft::new::<StaffSession>(Algorithm::Es256, &name, &common, &body).unwrap();
            let signature = self.token_key.sign(draft.bytes());
            draft.sign(&signature).unwrap().as_str().to_owned()
        } else {
            let body = Session {
                subject: word(PERSON),
                session: word(SESSION),
                role: Role::Customer,
                acting_for: None,
                bound_to: word(&url(bound.as_bytes())),
                channel: Channel::App,
                way: SignInWay::Device,
                at: iat,
            };
            let name = word("token-1");
            let draft = Draft::new::<Session>(Algorithm::Es256, &name, &common, &body).unwrap();
            let signature = self.token_key.sign(draft.bytes());
            draft.sign(&signature).unwrap().as_str().to_owned()
        };
        let content = url(proofs::Hash::of(content).as_bytes());
        let mut nonce = [0; 16];
        nonce[..4].copy_from_slice(&NONCE.fetch_add(1, Ordering::SeqCst).to_be_bytes());
        let (iat, nonce) = (iat.write(), url(&nonce));
        let signed = signed_bytes(&token, op, &content, &iat, &nonce).unwrap();
        let (signature, key) = (url(&self.own.sign(&signed)), url(&self.own.public()));
        format!(
            r#"{{"bh":"{content}","iat":"{iat}","key":"{key}","nonce":"{nonce}","op":"{op}","sig":"{signature}","token":"{token}"}}"#
        )
    }
}

fn run(db: &TestDb, statements: &str) {
    db.psql("postgres", &["BEGIN", CAUSE, statements, "COMMIT"])
        .unwrap();
}

/// An open session of a person and one of a person of the staff.
fn seed(db: &TestDb, phone: &[u8], staff_browser: &[u8]) {
    for schema in ["identity", "staff", "message"] {
        run(
            db,
            &format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)"),
        );
    }
    let row = |bytes: [u8; 16]| hex(&bytes);
    let party = row(PartyId::parse(PERSON).unwrap().to_bytes());
    let session = row(SessionId::parse(SESSION).unwrap().to_bytes());
    let key = url(proofs::PersonKey::new(phone)
        .unwrap()
        .thumbprint()
        .as_bytes());
    run(
        db,
        &format!("INSERT INTO identity.access (party_id) VALUES ('{party}')"),
    );
    let device = "00000000-0000-7000-8000-0000000000d1";
    run(
        db,
        &format!(
            "INSERT INTO identity.device (id, party_id, registered_at) VALUES ('{device}', '{party}', now())"
        ),
    );
    run(
        db,
        &format!(
            "INSERT INTO identity.device_key (thumbprint, public_key, kind, device_id, party_id, \
             hardware_proof, enrolment, added_at) VALUES ('{key}', decode('{}', 'hex'), 'phone', \
             '{device}', '{party}', '\\x01', '\\x01', now())",
            hex(phone)
        ),
    );
    run(
        db,
        "UPDATE identity.device SET state = 'trusted', trusted_at = now(), trust_basis = '{pin}'",
    );
    run(
        db,
        &format!(
            "INSERT INTO identity.session (id, party_id, device_id, key, channel, path, state, way, \
             signed_in_at, sign_in_evidence, created_at, expires_at, last_token_at) VALUES ('{session}', \
             '{party}', '{device}', '{key}', 'app', 'known_device', 'active', 'pin', now(), '\\x01', now(), \
             now() + interval '1 day', now())"
        ),
    );
    let staff = row(StaffId::parse(STAFF).unwrap().to_bytes());
    let session = row(SessionId::parse(STAFF_SESSION).unwrap().to_bytes());
    let other = "00000000-0000-7000-8000-0000000000";
    run(
        db,
        &format!(
            "INSERT INTO staff.person (id, name_sealed, work_email_sealed, work_phone_sealed, \
             unit, place, person_group, state, invited_by, invited_with) VALUES ('{staff}', \
             '\\x01', '\\x01', '\\x01', 'finance', 'office', 'cell', 'invited', '{other}01', \
             '{other}02')"
        ),
    );
    for number in [1, 2] {
        run(
            db,
            &format!(
                "INSERT INTO staff.credential (id, person_id, credential_id, public_key, \
                 thumbprint, model, kind, state, approved_by) VALUES ('{other}1{number}', \
                 '{staff}', '\\x0{number}', decode(repeat('0{number}', 65), 'hex'), \
                 decode(repeat('0{number}', 32), 'hex'), 'm', 'security_key', 'active', \
                 '{other}01')"
            ),
        );
    }
    run(db, "UPDATE staff.person SET state = 'active'");
    let browser = proofs::PersonKey::new(staff_browser).unwrap().thumbprint();
    run(
        db,
        &format!(
            "INSERT INTO staff.session (id, person_id, credential_id, browser_key, network, \
             started_at, last_seen_at, ends_at) VALUES ('{session}', '{staff}', '{other}11', \
             '\\x{}', 'n', now(), now(), now() + interval '8 hours')",
            hex(browser.as_bytes())
        ),
    );
}

/// The programs of the other packages, built beside this one.
fn built(package: &str, binary: &str) -> PathBuf {
    let done = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--offline", "-p", package])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(done.success(), "{package}");
    Path::new(env!("CARGO_BIN_EXE_identity")).with_file_name(binary)
}

/// The status of the next calls until it is `wanted`, which has to happen within 5 s.
async fn within<F: Future<Output = u16>>(wanted: u16, mut call: impl FnMut() -> F) -> u16 {
    let from = Timer::now();
    loop {
        let status = call().await;
        if status == wanted || from.elapsed() > Duration::from_secs(5) {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

const IDENTITY: &str = "wallet.v1.IdentityService";
const STAFF_SERVICE: &str = "wallet.v1.StaffService";
const MESSAGES: &str = "wallet.v1.MessageService";

// Verifies: IDN-054, ARC-087, STF-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_ends_is_refused_by_every_program_within_five_seconds() {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let own = [
        identity::MIGRATIONS,
        staff::MIGRATIONS,
        messages::MIGRATIONS,
    ];
    let migrations: Vec<_> = kit.into_iter().chain(own.concat()).collect();
    let db = TestDb::new(&migrations).await;
    let [identity_lists, staff_lists, identity_tokens, staff_tokens] =
        std::array::from_fn(|_| Signer::new());
    let person = Person {
        token_key: &identity_tokens,
        own: Signer::new(),
    };
    let staff_person = Person {
        token_key: &staff_tokens,
        own: Signer::new(),
    };
    seed(&db, &person.own.public(), &staff_person.own.public());
    // Every program has had an answer of the watch before: a later start goes on with what it
    // knows. The first start is tried with the real watch.
    for schema in ["identity", "staff", "message"] {
        run(
            &db,
            &format!("INSERT INTO {schema}.kit_heard (one, named) VALUES (true, 0)"),
        );
    }
    let none = Boundaries::default();
    let mut ctx = kit_testdb::context(&db.open("identity", LIMITS), "stf_1");
    identity::add_token_key(&mut ctx, &none, "token-1", &identity_tokens.public())
        .await
        .unwrap();
    let mut ctx = kit_testdb::context(&db.open("staff", LIMITS), "stf_1");
    staff::add_token_key(&mut ctx, &none, "staff-1", &staff_tokens.public())
        .await
        .unwrap();

    let port = Command::new("docker")
        .args([
            "port",
            &format!("wallet-testdb-{}", std::process::id()),
            "5432/tcp",
        ])
        .output()
        .unwrap();
    let port = String::from_utf8(port.stdout).unwrap();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lists");
    drop(std::fs::remove_dir_all(&folder));
    let cell = Cell {
        database: port.lines().next().unwrap().to_owned(),
        folder,
        db,
        authority: Authority::new(),
    };
    let identity_public = format!("identity {}\n", hex(&identity_lists.public()));
    let staff_public = format!("staff {}\n", hex(&staff_lists.public()));
    let secret = "07".repeat(32);
    let identity_part = part(Module::Identity);
    let identity = cell.start(
        Path::new(env!("CARGO_BIN_EXE_identity")),
        identity_part,
        &[
            (
                "module",
                format!("hash {secret}\nseal {secret}\n").into_bytes(),
            ),
            ("list-key", identity_lists.document.clone()),
            ("lists", identity_public.clone().into_bytes()),
        ],
        "",
    );
    let staff_part = part(Module::Staff);
    let staff = cell.start(
        &built("staffing-part", "staff-access"),
        staff_part,
        &[
            ("module", secret.clone().into_bytes()),
            ("list-key", staff_lists.document.clone()),
            ("lists", staff_public.clone().into_bytes()),
        ],
        "",
    );
    let messages_part = part(Module::Messages);
    std::fs::create_dir_all(cell.keys(messages_part)).unwrap();
    let at = cell.keys(messages_part);
    let at = at.parent().unwrap();
    let (_configured, released) = Configured::new(at, &cell.authority, "").await;
    let messages = cell.start(
        &built("service-part", "service"),
        messages_part,
        &[
            (
                "module",
                format!("mark {secret}\nseal {secret}\n").into_bytes(),
            ),
            (
                "lists",
                format!("{identity_public}{staff_public}").into_bytes(),
            ),
        ],
        &format!(
            "module = messages\ncurrency = ETB\ntown = Town\nwebAddress = https://a.example\n\
             pointsCurrency = XPA\nidentity.address = {}\nstaff.address = {}\n{released}",
            identity.1, staff.1
        ),
    );
    let cell = &cell;
    let person = &person;
    let staff_person = &staff_person;
    let inbox = async || {
        let pass = person.pass(false, "message.ListInbox", b"{}");
        let to = (&messages, messages_part);
        cell.call(to, MESSAGES, "ListInbox", &pass).await
    };
    let sessions = async || {
        let pass = person.pass(false, "identity.ListSessions", b"{}");
        let to = (&identity, identity_part);
        cell.call(to, IDENTITY, "ListSessions", &pass).await
    };
    // The pass is taken at `messages`, and only the level that no part tells yet is missing.
    assert_eq!(within(403, inbox).await, 403);
    // Its own program takes the pass too and, knowing of no stop order, answers.
    assert_eq!(within(200, sessions).await, 200);
    let campaigns = async || {
        let pass = staff_person.pass(true, "message.ListCampaigns", b"{}");
        let to = (&messages, messages_part);
        cell.call(to, MESSAGES, "ListCampaigns", &pass).await
    };
    let own = async || {
        let pass = staff_person.pass(true, "staff.ListSessions", b"{}");
        let to = (&staff, staff_part);
        cell.call(to, STAFF_SERVICE, "ListSessions", &pass).await
    };
    // Staff hold no rights in the lists yet: the pass is taken and the right is missing.
    assert_eq!(within(403, campaigns).await, 403);
    assert_eq!(within(200, own).await, 200);

    let pass = person.pass(false, "identity.SignOut", b"{}");
    let to = (&identity, identity_part);
    assert_eq!(cell.call(to, IDENTITY, "SignOut", &pass).await, 200);
    assert_eq!(within(401, inbox).await, 401);
    assert_eq!(within(401, sessions).await, 401);
    assert_eq!(campaigns().await, 403, "staff are not touched");

    let body = br#"{"sessionId":"ses_01jv000000e00800000000000e"}"#;
    let pass = staff_person.pass(true, "staff.EndSession", body);
    let to = (&staff, staff_part);
    assert_eq!(cell.call(to, STAFF_SERVICE, "EndSession", &pass).await, 200);
    assert_eq!(within(401, campaigns).await, 401);
    assert_eq!(within(401, own).await, 401);
}

const PARTIES: &str = "wallet.v1.PartyService";

// Verifies: IDN-124, TRS-012.
// Example: IDN-124/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_reason_of_a_stop_decides_whether_the_person_can_still_read() {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let own = [
        identity::MIGRATIONS,
        parties::MIGRATIONS,
        consent::MIGRATIONS,
    ];
    // The staff and the messages are seeded beside the person.
    let others = [staff::MIGRATIONS, messages::MIGRATIONS];
    let own = own.concat().into_iter().chain(others.concat());
    let migrations: Vec<_> = kit.into_iter().chain(own).collect();
    let db = TestDb::new(&migrations).await;
    for schema in ["party", "consent"] {
        let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
        run(&db, &limit);
    }
    let [identity_lists, identity_tokens] = std::array::from_fn(|_| Signer::new());
    let person = Person {
        token_key: &identity_tokens,
        own: Signer::new(),
    };
    seed(&db, &person.own.public(), &Signer::new().public());
    run(
        &db,
        "INSERT INTO identity.kit_heard (one, named) VALUES (true, 0)",
    );
    let none = Boundaries::default();
    let mut ctx = kit_testdb::context(&db.open("identity", LIMITS), "stf_1");
    identity::add_token_key(&mut ctx, &none, "token-1", &identity_tokens.public())
        .await
        .unwrap();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("own-stop");
    drop(std::fs::remove_dir_all(&folder));
    let cell = Cell {
        database: harness::database_address(),
        folder,
        db,
        authority: Authority::new(),
    };
    let lists = format!("identity {}\n", hex(&identity_lists.public()));
    let secret = "07".repeat(32);
    let identity_part = part(Module::Identity);
    let identity = cell.start(
        Path::new(env!("CARGO_BIN_EXE_identity")),
        identity_part,
        &[
            (
                "module",
                format!("hash {secret}\nseal {secret}\n").into_bytes(),
            ),
            ("list-key", identity_lists.document.clone()),
            ("lists", lists.clone().into_bytes()),
        ],
        "",
    );
    let folder = cell.folder.join("watch");
    let (_watch, watch_at, watch_key) = watch::serve(&cell.db, &folder, &cell.authority);
    let people_part = part(Module::Parties);
    let more = format!(
        "identity.address = {}\nwatch.address = {watch_at}\n\
         consent.listen = {}\nconsent.health = {}\n",
        identity.1,
        free_port(),
        free_port()
    );
    let people = cell.start(
        &built("people-part", "people"),
        people_part,
        &[
            (
                "module",
                format!("mark {secret}\nseal {secret}\n").into_bytes(),
            ),
            ("persons", format!("1 {}\n", "09".repeat(32)).into_bytes()),
            ("lists", lists.into_bytes()),
            ("watch", watch_key.into_bytes()),
        ],
        &more,
    );
    let (cell, person, people) = (&cell, &person, (&people, people_part));
    let ask = async |name: &str, body: String| {
        let op = format!("party.{name}");
        let pass = person.pass(false, &op, body.as_bytes());
        cell.send(people, PARTIES, name, &pass, body.as_bytes())
            .await
    };
    let body = format!(r#"{{"partyId":"{PERSON}","purpose":"sign_in"}}"#);
    let read = async || ask("Get", body.clone()).await;
    let body = format!(r#"{{"partyId":"{PERSON}","language":"am"}}"#);
    let change = async || ask("Update", body.clone()).await;
    // Without a stop both reach the module: the person is not known there, and the change
    // asks for a level that no part tells yet (`WLT-0015`).
    // Until the lists of `identity` have arrived nobody is known at the door.
    let from = Timer::now();
    while read().await.0 == 401 && from.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let free = read().await;
    assert!(![401, 403, 503].contains(&free.0), "{free:?}");
    let free = change().await;
    assert!(free.1.contains("WLT-0015"), "{free:?}");

    // The door refuses with no code of its own: an empty message.
    let held = |answer: &(u16, String)| answer.0 == 403 && !answer.1.contains("WLT-");
    let scope = format!("party:{PERSON}");
    watch::stop(&cell.db, 1, &scope, "own_stop");
    let from = Timer::now();
    while !held(&change().await) && from.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let changed = change().await;
    assert!(held(&changed), "{changed:?}");
    let answer = read().await;
    assert!(![401, 403, 503].contains(&answer.0), "{answer:?}");

    watch::stop(&cell.db, 2, &scope, "fraud");
    let from = Timer::now();
    while !held(&read().await) && from.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let answer = read().await;
    assert!(held(&answer), "{answer:?}");
    let changed = change().await;
    assert!(held(&changed), "{changed:?}");
}
