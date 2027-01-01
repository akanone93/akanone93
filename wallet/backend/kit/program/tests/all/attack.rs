// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks over a real connection on a door over a real database: what a taken-over caller
//! can send. The module is a small one of this test, with a write, an act and a read.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kit_contract::Module;
use kit_db::Database;
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::{SystemClock, SystemRandom};
use kit_program::client::{self, CallFault, Request, Target};
use kit_program::ground::{Asked, Ground, PerCall, Persons};
use kit_program::relay::Relay;
use kit_program::server::{Served, serve};
use kit_program::tls::FolderSource;
use kit_record::{Journal, RECORD_MIGRATION};
use kit_request::{COPIES_MIGRATION, EdgePart, Home, PASS_MIGRATION, Part, Purposes};
use kit_telemetry::Buffer;
use kit_testdb::{LIMITS, TestDb};
use proofs::Env;
use tokio::net::TcpListener;

use crate::authority::{Authority, NOW};
use crate::passes::{Make, Signer, World, keyed_pass, staff_signature};
use crate::permits::{DbDoor, Module_, OPERATIONS, Vouchers};

/// Stops the program at the boundary with this flow and step, while it is armed.
#[derive(Default)]
pub struct Stop(Mutex<Option<(&'static str, &'static str)>>);

impl Stop {
    pub fn at(flow: &'static str, step: &'static str) -> Self {
        Self(Mutex::new(Some((flow, step))))
    }
}

impl Watch for Stop {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        let armed = *self.0.lock().unwrap();
        assert!(
            armed != Some((boundary.flow, boundary.step)),
            "stopped here"
        );
    }
}

const SERVICE: &str = "wallet.v1.VoucherService";
pub const SERVER: Part = Part::Own("service", Module::Messages);
const CARDS: Part = Part::Own("service", Module::Cards);
const API: Part = Part::Edge(EdgePart::Api);
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
pub const BODY: &str = r#"{"id":"one"}"#;

pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn run(db: &TestDb, statement: &str) {
    db.psql("postgres", &["BEGIN", CAUSE, statement, "COMMIT"])
        .unwrap();
}

pub async fn database() -> TestDb {
    let permits = kit_db::Migration::new(
        900,
        "0900_permits",
        "SELECT kit.add_module('permits');
         SELECT kit.add_part('message', '{permits}', '{}');
         CREATE TABLE permits.voucher (
             key uuid PRIMARY KEY, item text NOT NULL CHECK (item <> 'boom'),
             cause_id uuid NOT NULL);
         SELECT kit.keep('permits.voucher', 'state');",
    );
    TestDb::new(&[PASS_MIGRATION, RECORD_MIGRATION, COPIES_MIGRATION, permits]).await
}

pub struct Cell {
    pub db: TestDb,
    pub world: World,
    /// The registered purposes of the programs that start from now on.
    purposes: Option<Arc<Purposes>>,
    pub authority: Authority,
    pub folder: PathBuf,
    stop: Arc<Stop>,
    module: Arc<Module_>,
    sent: AtomicU32,
}

/// One request as a caller makes it.
#[derive(Clone, Copy)]
pub struct Sent<'a> {
    pub from: Part,
    pub module: Option<Module>,
    pub operation: &'a str,
    pub body: &'a str,
    pub pass: Option<&'a str>,
    /// Staff signatures beside the pass.
    pub signed: Option<&'a str>,
    pub key: u32,
    pub purpose: Option<&'a str>,
    /// The header `wallet-approval`.
    pub approval: Option<&'a str>,
}

impl Sent<'_> {
    pub fn add(pass: &str) -> Sent<'_> {
        Sent {
            from: API,
            module: None,
            operation: "Add",
            body: BODY,
            pass: Some(pass),
            signed: None,
            key: 1,
            purpose: None,
            approval: None,
        }
    }
}

impl Cell {
    /// A cell whose copies are empty.
    pub async fn empty(name: &str) -> Self {
        let db = database().await;
        run(&db, "SELECT kit.set_record_limit('permits', 1000, 2000)");
        Self {
            folder: Path::new(env!("CARGO_TARGET_TMPDIR")).join(name),
            authority: Authority::new(),
            stop: Arc::default(),
            module: Arc::default(),
            sent: AtomicU32::new(0),
            db,
            world: World::new(),
            purposes: None,
        }
    }

    pub(crate) async fn new(name: &str) -> Self {
        let cell = Self::empty(name).await;
        run(
            &cell.db,
            "INSERT INTO permits.kit_copy_list (owner, n, as_of) VALUES ('identity', 1, now())",
        );
        cell
    }

    pub fn home(&self, part: Part) -> Home {
        Home {
            cell: self.world.cell,
            env: Env::Test,
            part,
        }
    }

    /// One instance of the program; its address.
    async fn instance(&self, number: u8) -> Target {
        let persons = Persons {
            setup: self.world.setup("service/messages"),
            keys: self.world.keys.clone(),
            rights: None,
            approvals: None,
        };
        self.program(number, persons).await
    }

    pub async fn program(&self, number: u8, persons: Persons) -> Target {
        let database: Database = self.db.open("message", LIMITS);
        let own = self
            .authority
            .issue(&[&self.home(SERVER).identity(SERVER)], NOW);
        let folder = self.folder.join(format!("server-{number}"));
        let source = Arc::new(FolderSource::new(self.authority.folder(&folder, &own)));
        let ground = Arc::new(Ground {
            module: Vouchers,
            database,
            journal: Journal::new("service", [number; 16], kit_db::Digest::new([9; 32])).unwrap(),
            boundaries: Boundaries::watched(self.stop.clone()),
            persons: Some(persons),
            orders: None,
        });
        let (module, made) = (self.module.clone(), ground.clone());
        let served = Served {
            home: self.home(SERVER),
            service: SERVICE,
            operations: OPERATIONS,
            shared: &[],
            door: move |asked: Asked| {
                let ground = made.clone();
                DbDoor(module.clone(), PerCall { ground, asked })
            },
            audit: ground,
            source,
            time: Arc::new(SystemClock),
            random: Arc::new(SystemRandom),
            sink: Arc::new(Buffer::new(64)),
            purposes: self.purposes.clone(),
            intake: None,
            relay: None,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let never = std::future::pending();
            serve(served, listener, never, Duration::ZERO)
                .await
                .unwrap();
        });
        Target {
            part: SERVER,
            address,
            service: SERVICE,
            boundaries: Boundaries::default(),
        }
    }

    /// A program whose module has these operations and this door; its address.
    pub(crate) async fn acting<D, F>(
        &self,
        part: Part,
        persons: Persons,
        operations: &'static [kit_contract::Operation],
        door: F,
    ) -> Target
    where
        D: kit_contract::Door + 'static,
        F: Fn(Asked) -> D + Send + Sync + 'static,
    {
        let named = (SERVICE, operations, None);
        self.running(&self.db, part, persons, named, door).await
    }

    /// The same with its own records, service and ways to modules behind it.
    pub(crate) async fn running<D, F>(
        &self,
        db: &TestDb,
        part: Part,
        persons: Persons,
        (service, operations, relay): (
            &'static str,
            &'static [kit_contract::Operation],
            Option<Arc<Relay>>,
        ),
        door: F,
    ) -> Target
    where
        D: kit_contract::Door + 'static,
        F: Fn(Asked) -> D + Send + Sync + 'static,
    {
        let own = self
            .authority
            .issue(&[&self.home(part).identity(part)], NOW);
        let folder = self.folder.join(service);
        let ground = Arc::new(Ground {
            module: Vouchers,
            database: db.open("message", LIMITS),
            journal: Journal::new("service", [8; 16], kit_db::Digest::new([9; 32])).unwrap(),
            boundaries: Boundaries::default(),
            persons: Some(persons),
            orders: None,
        });
        let served = Served {
            home: self.home(part),
            service,
            operations,
            shared: &[],
            door,
            audit: ground,
            source: Arc::new(FolderSource::new(self.authority.folder(&folder, &own))),
            time: Arc::new(SystemClock),
            random: Arc::new(SystemRandom),
            sink: Arc::new(Buffer::new(64)),
            purposes: self.purposes.clone(),
            intake: None,
            relay,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let never = std::future::pending();
            serve(served, listener, never, Duration::ZERO)
                .await
                .unwrap();
        });
        Target {
            part,
            address,
            service,
            boundaries: Boundaries::default(),
        }
    }

    pub fn pass<'a>(&'a self, change: impl FnOnce(&mut Make<'a>)) -> String {
        let number = self.sent.fetch_add(1, Ordering::SeqCst);
        let mut make = Make::of("message.SetPreferences", &self.world.phone);
        make.content = BODY.as_bytes();
        make.made = now();
        make.nonce = u8::try_from(number).unwrap();
        change(&mut make);
        String::from_utf8(self.world.pass(&make)).unwrap()
    }

    fn fresh(&self) {
        run(&self.db, "UPDATE permits.kit_copy_list SET as_of = now()");
    }

    pub async fn send(&self, to: &Target, sent: Sent<'_>) -> Result<(u16, String), CallFault> {
        self.fresh();
        self.send_stale(to, sent).await
    }

    pub async fn send_stale(
        &self,
        to: &Target,
        sent: Sent<'_>,
    ) -> Result<(u16, String), CallFault> {
        let identity = self
            .authority
            .issue(&[&self.home(sent.from).identity(sent.from)], NOW);
        let folder = self.folder.join(sent.from.name().replace('/', "-"));
        let number = self.sent.fetch_add(1, Ordering::SeqCst);
        let folder = self
            .authority
            .folder(&folder.join(number.to_string()), &identity);
        let source = Arc::new(FolderSource::new(folder));
        let key = format!("00000000-0000-7000-8000-{:012}", sent.key);
        let mut headers = vec![("wallet-key", key.as_str())];
        headers.extend(sent.pass.map(|pass| ("wallet-pass", pass)));
        headers.extend(sent.signed.map(|signed| ("wallet-signatures", signed)));
        headers.extend(sent.approval.map(|id| ("wallet-approval", id)));
        let request = Request {
            operation: sent.operation,
            module: sent.module,
            purpose: sent
                .purpose
                .unwrap_or_else(|| Module::Cards.purposes().first().copied().unwrap()),
            body: sent.body.as_bytes(),
            time: Duration::from_secs(10),
            headers: &headers,
        };
        let time = Arc::new(SystemClock);
        client::call(source, self.home(sent.from), to, request, time)
            .await
            .map(|answer| {
                let body = String::from_utf8_lossy(&answer.body).into_owned();
                (answer.status, body)
            })
    }

    async fn status(&self, to: &Target, sent: Sent<'_>) -> u16 {
        self.send(to, sent).await.unwrap().0
    }

    fn permits(&self) -> String {
        self.db.ask("SELECT count(*) FROM permits.voucher")
    }

    pub fn records(&self, kind: &str) -> String {
        self.db.ask(&format!(
            "SELECT count(*) FROM permits.kit_records WHERE kind = '{kind}'"
        ))
    }
}

// Verifies: ARC-087, PRF-016.
// Example: ARC-087/b.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_counts_once_for_its_person_operation_content_cell_and_time() {
    let cell = Cell::new("passes").await;
    let server = cell.instance(1).await;
    let other_phone = Signer::new();
    let other_public = other_phone.public();
    let elsewhere = World::other_cell();
    let wrong = [
        ("operation", cell.pass(|m| m.op = "message.GetPreferences")),
        ("content", cell.pass(|m| m.content = br#"{"id":"two"}"#)),
        // The key of another person beside a good token.
        ("person", cell.pass(|m| m.shown = Some(&other_public))),
        ("cell", cell.pass(|m| m.cell = Some(elsewhere))),
        ("old", cell.pass(|m| m.made -= 61_000)),
        ("future", cell.pass(|m| m.made += 5_000)),
        ("garbage", "{}".to_owned()),
    ];
    for (case, pass) in &wrong {
        assert_eq!(cell.status(&server, Sent::add(pass)).await, 401, "{case}");
    }
    assert_eq!(cell.permits(), "0");
    assert_eq!(cell.records("denied"), "7");
    let pass = cell.pass(|_| {});
    // A copy that is not complete, and a caller that may not bring a person by itself.
    run(
        &cell.db,
        "UPDATE permits.kit_copy_list SET as_of = now() - interval '6 seconds'",
    );
    let stale = cell.send_stale(&server, Sent::add(&pass)).await;
    assert_eq!(stale.unwrap().0, 401);
    let inner = Sent {
        from: CARDS,
        ..Sent::add(&pass)
    };
    assert_eq!(cell.status(&server, inner).await, 403);
    assert_eq!(cell.status(&server, Sent::add(&pass)).await, 200);
    assert_eq!(
        (cell.permits().as_str(), cell.records("change").as_str()),
        ("1", "1")
    );
    // Used twice: with the same key and with another.
    assert_eq!(cell.status(&server, Sent::add(&pass)).await, 401);
    let again = Sent {
        key: 2,
        ..Sent::add(&pass)
    };
    assert_eq!(cell.status(&server, again).await, 401);
    assert_eq!(cell.permits(), "1");
    // An act notes its pass before it acts.
    let spend = cell.pass(|m| m.op = "message.TestTemplate");
    let spend = Sent {
        operation: "Spend",
        ..Sent::add(&spend)
    };
    assert_eq!(cell.status(&server, spend).await, 200);
    assert_eq!(cell.status(&server, spend).await, 401);
    assert_eq!(cell.module.0.load(Ordering::SeqCst), 1);
    let ended = cell.pass(|_| {});
    run(
        &cell.db,
        &format!(
            "INSERT INTO permits.kit_copy_ended (session) VALUES ('{}')",
            hex(&cell.world.session.to_bytes())
        ),
    );
    assert_eq!(cell.status(&server, Sent::add(&ended)).await, 401);
}

// Verifies: ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn staff_signatures_and_a_pass_without_a_token_open_nothing_elsewhere() {
    let cell = Cell::new("handed-on").await;
    let server = cell.instance(1).await;
    let later = now() + 60_000;
    let one = |credential| staff_signature("message.SetPreferences", b"all", credential, later);
    let both = format!("{},{}", one(1), one(2));
    let pass = cell.pass(|_| {});
    let signed = Some(both.as_str());
    let beside_a_person = Sent {
        signed,
        ..Sent::add(&pass)
    };
    assert_eq!(cell.status(&server, beside_a_person).await, 401);
    let without_a_pass = Sent {
        pass: None,
        signed,
        module: Some(Module::Cards),
        from: CARDS,
        ..Sent::add(&pass)
    };
    assert_eq!(cell.status(&server, without_a_pass).await, 401);
    let bare = keyed_pass(
        "",
        "message.SetPreferences",
        BODY.as_bytes(),
        now(),
        9,
        &cell.world.phone,
    );
    assert_eq!(cell.status(&server, Sent::add(&bare)).await, 401);
    assert_eq!(cell.permits(), "0");
    assert_eq!(cell.status(&server, Sent::add(&pass)).await, 200);
}

// Verifies: ARC-088.
// Example: ARC-087/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_without_a_person_is_held_to_its_purpose_and_rate() {
    let mut cell = Cell::new("purposed").await;
    let purpose = Module::Cards.purposes().first().copied().unwrap();
    let file = format!(
        "instances 1\n\
         message.GetPreferences cards {purpose} 2 id\n\
         message.SetPreferences cards {purpose} 1 id\n"
    );
    cell.purposes = Purposes::read(&file).map(Arc::new);
    let server = cell.instance(1).await;
    let read = Sent {
        from: CARDS,
        module: Some(Module::Cards),
        operation: "Count",
        pass: None,
        ..Sent::add("")
    };
    let other = Sent {
        purpose: Module::Cards.purposes().get(1).copied(),
        ..read
    };
    assert_eq!(cell.status(&server, other).await, 403, "no rule");
    assert_eq!(cell.records("read"), "0");
    assert_eq!(cell.status(&server, read).await, 200);
    assert_eq!(cell.status(&server, read).await, 200);
    assert_eq!(cell.status(&server, read).await, 429, "above the rate");
    assert_eq!(cell.records("read"), "2");
    // Two connections at one moment, one record left.
    let write = |key| Sent {
        operation: "Add",
        key,
        ..read
    };
    let (first, second) = tokio::join!(
        cell.status(&server, write(21)),
        cell.status(&server, write(22))
    );
    assert_eq!((first.min(second), first.max(second)), (200, 429));
    assert_eq!(cell.permits(), "1");
}

// Verifies: PRF-016.
#[tokio::test(flavor = "multi_thread")]
async fn one_pass_at_two_instances_at_one_moment_changes_once() {
    let cell = Cell::new("two-instances").await;
    let (first, second) = (cell.instance(1).await, cell.instance(2).await);
    for round in 0..5 {
        let pass = cell.pass(|_| {});
        let one = Sent {
            key: 10 + round,
            ..Sent::add(&pass)
        };
        let two = Sent {
            key: 100 + round,
            ..Sent::add(&pass)
        };
        cell.fresh();
        let (a, b) = tokio::join!(cell.send_stale(&first, one), cell.send_stale(&second, two));
        let mut found = [a.unwrap().0, b.unwrap().0];
        found.sort_unstable();
        assert_eq!(found, [200, 401], "round {round}");
    }
    assert_eq!(cell.permits(), "5");
}

// Verifies: ARC-004, ARC-031, ARC-088, SCR-050, SCR-055.
#[tokio::test(flavor = "multi_thread")]
async fn a_caller_gets_nothing_by_names_bodies_or_errors() {
    let cell = Cell::new("names-bodies").await;
    let server = cell.instance(1).await;
    let module = Sent {
        from: CARDS,
        module: Some(Module::Cards),
        pass: None,
        ..Sent::add("")
    };
    assert_eq!(cell.status(&server, module).await, 200);
    let purpose = Some("lending.Invented");
    let foreign = Sent { purpose, ..module };
    assert_eq!(cell.status(&server, foreign).await, 403);
    let purpose = Module::Lending.purposes().first().copied();
    let foreign = Sent { purpose, ..module };
    assert_eq!(cell.status(&server, foreign).await, 403);
    let claims = [Module::Lending, Module::Messages, Module::Staff];
    for claimed in claims {
        let sent = Sent {
            module: Some(claimed),
            ..module
        };
        assert_eq!(cell.status(&server, sent).await, 403, "{claimed:?}");
    }
    let unnamed = Sent {
        operation: "Drop",
        ..module
    };
    assert_ne!(cell.status(&server, unnamed).await, 200);
    // The same key with other content.
    let other = Sent {
        body: r#"{"id":"two"}"#,
        ..module
    };
    let (status, body) = cell.send(&server, other).await.unwrap();
    assert_ne!(status, 200, "{body}");
    let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    let large = " ".repeat(4 * 1024 * 1024 + 1);
    for body in [deep.as_str(), r#"{"id":"one","id":"two"}"#] {
        let sent = Sent {
            body,
            key: 3,
            ..module
        };
        assert_eq!(cell.status(&server, sent).await, 400);
    }
    let sent = Sent {
        body: &large,
        key: 3,
        ..module
    };
    let found = cell.send(&server, sent).await;
    assert!(!matches!(found, Ok((200, _))), "{found:?}");
    // What the database says stays inside.
    let boom = Sent {
        body: r#"{"id":"boom"}"#,
        key: 4,
        ..module
    };
    let (status, body) = cell.send(&server, boom).await.unwrap();
    assert_eq!(status, 500, "{body}");
    for word in ["voucher", "constraint", "check", "boom", "relation"] {
        assert!(!body.contains(word), "{body}");
    }
    assert_eq!(cell.permits(), "1");
}

// Verifies: ARC-021, PRF-012.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_every_boundary_and_a_repeat_with_the_same_key_change_once() {
    let cell = Cell::new("stopped").await;
    let server = cell.instance(1).await;
    // Before the transaction, and between the change and its record.
    for (number, step) in [(1_u32, "commit"), (2, "record")] {
        *cell.stop.0.lock().unwrap() = Some(("message.SetPreferences", step));
        let pass = cell.pass(|_| {});
        let sent = Sent {
            key: number,
            ..Sent::add(&pass)
        };
        let stopped = cell.send(&server, sent).await;
        assert_eq!(stopped, Err(CallFault::Unknown), "{step}");
        let before = (number - 1).to_string();
        assert_eq!(cell.permits(), before, "{step}");
        assert_eq!(
            cell.records("change"),
            ((number - 1) * 2).to_string(),
            "{step}"
        );
        *cell.stop.0.lock().unwrap() = None;
        for _ in 0..2 {
            let pass = cell.pass(|_| {});
            let sent = Sent {
                key: number,
                ..Sent::add(&pass)
            };
            assert_eq!(cell.status(&server, sent).await, 200, "{step}");
        }
        assert_eq!(cell.permits(), number.to_string(), "{step}");
    }
    // An act stopped before its record does nothing.
    *cell.stop.0.lock().unwrap() = Some(("message.TestTemplate", "record"));
    let spend = cell.pass(|m| m.op = "message.TestTemplate");
    let spend = Sent {
        operation: "Spend",
        ..Sent::add(&spend)
    };
    assert_eq!(cell.send(&server, spend).await, Err(CallFault::Unknown));
    assert_eq!(cell.module.0.load(Ordering::SeqCst), 0);
    *cell.stop.0.lock().unwrap() = None;
    assert_eq!(cell.status(&server, spend).await, 200);
    assert_eq!(cell.module.0.load(Ordering::SeqCst), 1);
    // Without a record limit nothing changes and nothing is answered.
    let none = database().await;
    let bare = Cell { db: none, ..cell };
    let server = bare.instance(3).await;
    let sent = Sent {
        from: CARDS,
        module: Some(Module::Cards),
        pass: None,
        ..Sent::add("")
    };
    let found = bare.send_stale(&server, sent).await.unwrap();
    assert_eq!(found.0, 503, "{found:?}");
    assert_eq!(bare.permits(), "0");
}
