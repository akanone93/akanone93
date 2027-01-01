// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Real connections on this machine, with a door that answers after a while.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit_contract::{
    Access, Approval, Assurance, Body, Call, Caller, Door, Effect, Halted, Misfit, Module,
    Operation, Reading, Rule, Wire,
};
use kit_ids::{CellId, SystemClock, SystemRandom};
use kit_program::ask::{Asking, NoAnswer, PassOn, Question, intention};
use kit_program::client::{self, CallFault, Request, Target};
use kit_program::ground::{Asked, Audit, Told};
use kit_program::health::{self, Health};
use kit_program::server::{Served, Stopped, serve};
use kit_program::tls::FolderSource;
use kit_request::{Home, Part};
use kit_telemetry::Buffer;
use proofs::Env;
use rustls::pki_types::pem::PemObject as _;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use crate::authority::{Authority, HOUR, Issued, NOW, exchange, withdraw};

const SERVICE: &str = "wallet.v1.ConfigService";
pub(crate) const OPERATIONS: &[Operation] = &[Operation {
    name: "ListVersions",
    full_name: "config.ListVersions",
    effect: Effect::Reads,
    access: &[Access::modules(&[Module::Reporting], &[Approval::None])],
    permissions: &[],
    feature: "",
    assurance: Assurance::Al0,
    steps: &[],
    acts: &[],
    confirmation: "",
    part: "",
    takes_id: false,
}];
const SERVER: Part = Part::Own("staff", Module::Configuration);
const REPORTING: Part = Part::Own("staff", Module::Reporting);
pub(crate) const PURPOSE: &str = "report.RequestReport";
const _: Caller = Caller::Staff;

#[derive(Clone, Default)]
struct Slow {
    wait: Duration,
    ended: Arc<AtomicU64>,
}

impl Door for Slow {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, _: &Call, _: &str, request: Body) -> Result<Body, Halted> {
        tokio::time::sleep(self.wait).await;
        self.ended.fetch_add(1, Ordering::SeqCst);
        Ok(request)
    }
}

#[derive(Clone, Default)]
struct Records(Arc<Mutex<Vec<Told>>>, Arc<AtomicBool>);

impl Audit for Records {
    async fn record(&self, _: &Asked, told: Told) -> bool {
        self.0.lock().unwrap().push(told);
        !self.1.load(Ordering::SeqCst)
    }
}

fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
        env: Env::Test,
        part,
    }
}

pub(crate) struct World {
    authority: Authority,
    folder: PathBuf,
    target: Target,
    records: Records,
    ended: Arc<AtomicU64>,
    pub(crate) stop: Option<oneshot::Sender<()>>,
    pub(crate) server: tokio::task::JoinHandle<Stopped>,
}

impl World {
    async fn new(name: &str, wait: Duration, grace: Duration) -> Self {
        let door = Slow {
            wait,
            ..Slow::default()
        };
        let ended = door.ended.clone();
        let mut world = Self::with(name, door, grace).await;
        world.ended = ended;
        world
    }

    pub(crate) async fn with<D: Door + Clone + 'static>(
        name: &str,
        door: D,
        grace: Duration,
    ) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let authority = Authority::new();
        let own = authority.issue(&[&home(SERVER).identity(SERVER)], NOW);
        let source = Arc::new(FolderSource::new(
            authority.folder(&folder.join("server"), &own),
        ));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let records = Records::default();
        let served = Served {
            home: home(SERVER),
            service: SERVICE,
            operations: OPERATIONS,
            shared: &[],
            door: move |_: Asked| door.clone(),
            audit: records.clone(),
            source,
            time: Arc::new(SystemClock),
            random: Arc::new(SystemRandom),
            sink: Arc::new(Buffer::new(64)),
            purposes: None,
            intake: None,
            relay: None,
        };
        let (stop, stopped) = oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            let stopped = async { drop(stopped.await) };
            serve(served, listener, stopped, grace).await.unwrap()
        });
        Self {
            authority,
            folder,
            target: Target {
                part: SERVER,
                address,
                service: SERVICE,
                boundaries: kit_flow::Boundaries::default(),
            },
            records,
            ended: Arc::default(),
            stop: Some(stop),
            server,
        }
    }

    /// The certificate folder of a caller.
    pub(crate) fn caller(&self, name: &str, identity: &Issued) -> Arc<FolderSource> {
        let folder = self.authority.folder(&self.folder.join(name), identity);
        Arc::new(FolderSource::new(folder))
    }

    pub(crate) fn reporting(&self) -> Issued {
        let name = home(SERVER).identity(REPORTING);
        self.authority.issue(&[&name], NOW)
    }

    pub(crate) async fn ask(
        &self,
        source: Arc<FolderSource>,
        module: Module,
        purpose: &str,
    ) -> Result<u16, CallFault> {
        let request = Request {
            operation: "ListVersions",
            module: Some(module),
            purpose,
            body: b"{}",
            time: Duration::from_secs(5),
            headers: &[],
        };
        let time = Arc::new(SystemClock);
        client::call(source, home(REPORTING), &self.target, request, time)
            .await
            .map(|answer| answer.status)
    }

    fn told(&self) -> Vec<Told> {
        self.records.0.lock().unwrap().clone()
    }
}

// Verifies: ARC-084, SCR-041.
// Verifies: SCR-040.
// Verifies: ARC-012.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_valid_certificate_of_a_named_part_connects() {
    let world = World::new("certificates", Duration::ZERO, Duration::from_secs(5)).await;
    let good = world.reporting();
    let source = world.caller("good", &good);
    assert_eq!(
        world.ask(source.clone(), Module::Reporting, PURPOSE).await,
        Ok(200)
    );
    let name = home(SERVER).identity(REPORTING);
    let other_cell = name.replace(
        "cel_01m8qedc00e008000000000001",
        "cel_01m8qedc00e008000000000002",
    );
    let unnamed = home(SERVER).identity(Part::Shared("pin"));
    let foreign = Authority::new();
    let wrong = [
        ("ended", world.authority.issue(&[&name], (-HOUR / 2, -1))),
        ("early", world.authority.issue(&[&name], (60, 600))),
        ("long", world.authority.issue(&[&name], (-60, 2 * HOUR))),
        ("cell", world.authority.issue(&[&other_cell], NOW)),
        ("part", world.authority.issue(&[&unnamed], NOW)),
        ("two", world.authority.issue(&[&name, &unnamed], NOW)),
        ("chain", foreign.issue(&[&name], NOW)),
    ];
    for (case, identity) in &wrong {
        let source = world.caller(case, identity);
        let found = world.ask(source, Module::Reporting, PURPOSE).await;
        assert!(found.is_err(), "{case}: {found:?}");
    }
    let told = world.told();
    let refused = told.iter().filter(|t| t.operation.is_none()).count();
    // A flood writes one record for each span of time, not one for each handshake.
    assert!(refused >= 1 && refused < wrong.len(), "{refused}");
    assert_eq!(world.ended.load(Ordering::SeqCst), 1);
    // The receiver shows a certificate of another part: the caller refuses it.
    let mut elsewhere = world.target.clone();
    elsewhere.part = Part::Own("staff", Module::Operations);
    let request = Request {
        operation: "ListVersions",
        module: Some(Module::Reporting),
        purpose: PURPOSE,
        body: b"{}",
        time: Duration::from_secs(5),
        headers: &[],
    };
    let time = Arc::new(SystemClock);
    let found = client::call(source, home(REPORTING), &elsewhere, request, time).await;
    assert_eq!(found, Err(CallFault::NotSent));
}

// Verifies: ARC-084, ARC-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_caller_cannot_name_itself_differently_and_nothing_goes_unrecorded() {
    let world = World::new("names", Duration::ZERO, Duration::from_secs(5)).await;
    let source = world.caller("good", &world.reporting());
    for (module, purpose) in [
        (Module::Configuration, "config.Activate"),
        (Module::Staff, PURPOSE),
        (Module::Reporting, "report.Invented"),
    ] {
        let found = world.ask(source.clone(), module, purpose).await;
        assert_eq!(found, Ok(403), "{module:?} {purpose}");
    }
    assert_eq!(world.ended.load(Ordering::SeqCst), 0);
    world.records.1.store(true, Ordering::SeqCst);
    let found = world.ask(source, Module::Reporting, PURPOSE).await;
    assert_eq!(found, Ok(503));
}

// Verifies: SCR-041.
#[tokio::test(flavor = "multi_thread")]
async fn tls_1_2_is_answered_with_an_alert() {
    let world = World::new("old", Duration::ZERO, Duration::from_secs(5)).await;
    // A hello of TLS 1.2: no list of versions.
    let mut hello = vec![3, 3];
    hello.extend([7; 32]);
    hello.extend([0, 0, 2, 0xc0, 0x2b, 1, 0]);
    let extensions = [0, 10, 0, 4, 0, 2, 0, 23, 0, 13, 0, 4, 0, 2, 4, 3];
    hello.extend([0, extensions.len() as u8]);
    hello.extend(extensions);
    let mut record = vec![
        22,
        3,
        1,
        0,
        hello.len() as u8 + 4,
        1,
        0,
        0,
        hello.len() as u8,
    ];
    record.extend(hello);
    let mut socket = TcpStream::connect(world.target.address).await.unwrap();
    socket.write_all(&record).await.unwrap();
    let mut answer = Vec::new();
    socket.read_to_end(&mut answer).await.unwrap();
    // An alert, fatal, `protocol_version`.
    assert_eq!(answer.first(), Some(&21), "{answer:?}");
    assert_eq!(answer[5..7], [2, 70], "{answer:?}");
}

// Verifies: ARC-084.
// Example: ARC-002/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_withdrawn_certificate_counts_on_an_open_connection() {
    let world = World::new("withdrawn", Duration::ZERO, Duration::from_secs(5)).await;
    let first = world.reporting();
    let source = world.caller("caller", &first);
    let config = kit_program::tls::client(
        source.clone(),
        home(REPORTING),
        SERVER,
        Arc::new(SystemClock),
    );
    let socket = TcpStream::connect(world.target.address).await.unwrap();
    let name = rustls::pki_types::ServerName::from(world.target.address.ip());
    let tls = tokio_rustls::TlsConnector::from(Arc::new(config.unwrap()));
    let mut stream = tls.connect(name, socket).await.unwrap();
    let request = format!(
        "POST /{SERVICE}/ListVersions HTTP/1.1\r\nhost: a\r\ncontent-type: application/json\r\n\
         wallet-module: reporting\r\nwallet-purpose: {PURPOSE}\r\ncontent-length: 2\r\n\r\n{{}}"
    );
    let mut ask = async || {
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = [0; 4096];
        let read = stream.read(&mut answer).await.unwrap();
        String::from_utf8_lossy(&answer[..read]).into_owned()
    };
    assert!(ask().await.starts_with("HTTP/1.1 200"));
    let server = world.folder.join("server");
    withdraw(&server, &first);
    assert!(ask().await.starts_with("HTTP/1.1 403"));
    // An exchange while running: the next call of the caller uses the new one.
    let caller = world.folder.join("caller");
    exchange(&caller, &world.reporting());
    let own = world
        .authority
        .issue(&[&home(SERVER).identity(SERVER)], NOW);
    exchange(&server, &own);
    assert_eq!(
        world.ask(source.clone(), Module::Reporting, PURPOSE).await,
        Ok(200)
    );
    // Without a list of what is withdrawn, nothing is accepted.
    std::fs::remove_file(server.join("withdrawn")).unwrap();
    assert!(world.ask(source, Module::Reporting, PURPOSE).await.is_err());
    assert!(rustls::pki_types::CertificateDer::from_pem_slice(first.pem.as_bytes()).is_ok());
}

// Verifies: ARC-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_what_runs_or_cuts_it_off_and_takes_nothing_new() {
    let cases = [
        (Duration::from_secs(5), Ok(200), 0),
        (Duration::from_millis(50), Err(CallFault::Unknown), 1),
    ];
    for (grace, expected, cut) in cases {
        let name = format!("stop-{cut}");
        let mut world = World::new(&name, Duration::from_millis(600), grace).await;
        let source = world.caller("caller", &world.reporting());
        let stop = world.stop.take().unwrap();
        let asked = world.ask(source.clone(), Module::Reporting, PURPOSE);
        let stopping = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            stop.send(()).unwrap();
            tokio::time::sleep(Duration::from_millis(10)).await;
            world.ask(source.clone(), Module::Reporting, PURPOSE).await
        };
        let (asked, late) = tokio::join!(asked, stopping);
        assert_eq!(asked, expected);
        assert_eq!(late, Err(CallFault::NotSent));
        assert_eq!((&mut world.server).await.unwrap(), Stopped { cut });
        assert_eq!(world.ended.load(Ordering::SeqCst), 1 - cut as u64);
    }
}

async fn get(address: std::net::SocketAddr, path: &str) -> String {
    let mut socket = TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nhost: a\r\n\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).await.unwrap();
    answer
}

// Verifies: ARC-043.
#[tokio::test(flavor = "multi_thread")]
async fn health_tells_each_dependency_and_only_this_machine() {
    let stopping = Arc::new(AtomicBool::new(false));
    let database = Arc::new(AtomicBool::new(true));
    let state = database.clone();
    let health = Arc::new(Health {
        dependencies: vec![(
            "database",
            Box::new(move || {
                let up = state.load(Ordering::SeqCst);
                Box::pin(async move { up })
            }),
        )],
        stopping: stopping.clone(),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(health::serve(health.clone(), listener));
    assert!(get(address, "/livez").await.starts_with("HTTP/1.1 200"));
    let ready = get(address, "/readyz").await;
    assert!(ready.starts_with("HTTP/1.1 200") && ready.ends_with(r#"{"database":"ok"}"#));
    assert!(get(address, "/other").await.starts_with("HTTP/1.1 404"));
    database.store(false, Ordering::SeqCst);
    let failed = get(address, "/readyz").await;
    assert!(failed.starts_with("HTTP/1.1 503") && failed.ends_with(r#"{"database":"fail"}"#));
    database.store(true, Ordering::SeqCst);
    stopping.store(true, Ordering::SeqCst);
    assert!(get(address, "/readyz").await.starts_with("HTTP/1.1 503"));
    assert!(get(address, "/livez").await.starts_with("HTTP/1.1 200"));
    let everywhere = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(1), health::serve(health, everywhere));
    assert!(ended.await.is_ok());
}

struct Echo;

#[derive(Debug, PartialEq, Eq)]
struct Note(String);

impl Wire for Note {
    fn decode(value: kit_contract::Value, _: Reading) -> Result<Self, Misfit> {
        let note = value.get("note").and_then(|note| note.as_str());
        let form = Misfit {
            field: "note",
            rule: Rule::Form,
        };
        note.map(|note| Self(note.to_owned())).ok_or(form)
    }

    fn write(&self) -> kit_contract::Value {
        serde_json::json!({ "note": self.0 })
    }
}

impl kit_contract::Declared for Echo {
    const OPERATION: &'static Operation = &OPERATIONS[0];
    type Request = Note;
    type Answer = Note;
}

// Verifies: ARC-004, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn a_typed_call_takes_only_an_answer_of_its_operation_and_sends_nothing_it_may_not() {
    let world = World::new("typed", Duration::from_millis(300), Duration::from_secs(1)).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let silent = listener.local_addr().unwrap();
    let source = world.caller("typed-asks", &world.reporting());
    let asking = |module, address| {
        let time: kit_program::tls::Time = Arc::new(SystemClock);
        Asking::new(module, home(REPORTING), source.clone(), time).reaching(
            Module::Configuration,
            address,
            SERVICE,
        )
    };
    let text = Note("a".to_owned());
    let question = |time| Question {
        purpose: PURPOSE,
        key: None,
        pass: None,
        time,
    };
    let long = question(Duration::from_secs(5));
    let good = asking(Module::Reporting, world.target.address);
    let answer = good.ask::<Echo>(Module::Configuration, &text, long).await;
    assert_eq!(answer, Ok(Note("a".to_owned())));
    let short = question(Duration::from_millis(50));
    let late = good.ask::<Echo>(Module::Configuration, &text, short).await;
    assert_eq!(late, Err(NoAnswer::Unknown));
    let none = asking(Module::Reporting, silent);
    let none = none.ask::<Echo>(Module::Configuration, &text, short).await;
    assert_eq!(none, Err(NoAnswer::Unknown));
    let nobody = good.ask::<Echo>(Module::Risk, &text, long).await;
    assert_eq!(nobody, Err(NoAnswer::NotSent));
    let pass = PassOn {
        pass: "x",
        operation: "report.RequestReport",
    };
    let handed = Question {
        pass: Some(pass),
        ..long
    };
    let handed = good.ask::<Echo>(Module::Configuration, &text, handed).await;
    assert_eq!(handed, Err(NoAnswer::NotSent));
    assert_eq!(intention(&["a", "bc"]), intention(&["a", "bc"]));
    assert_ne!(intention(&["a", "bc"]), intention(&["ab", "c"]));
}
