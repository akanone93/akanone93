// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database, the certificates and the server of a test.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use books::{Books, Clearing, Holdings, KEYS, Levels, Made, Prices};
use configuration::checks::Documents;
use configuration::pack::Pack;
use configuration::sign::{Cell, KeyList};
use configuration::{Compile, Reader, Rulebook};
use kit_contract::{Module, Value};
use kit_db::{DbError, Tx, Work};
use kit_ids::{BusinessZone, CellId, Clock, ClosingTime, PartyId, SystemClock, SystemRandom};
use kit_money::Currency;
use kit_program::client::{self, Request, Target};
use kit_program::config::Settings;
use kit_program::part::COMMON;
use kit_program::tls::FolderSource;
use kit_request::{Home, Part};
use kit_testdb::{LIMITS, TestDb};
use pricing_limits::{Learned, LocalZone, PlaceRules, PricingModule};
use proofs::Env;
use settlement::SettlementModule;

use crate::authority::{Authority, NOW};
use crate::configured::Configured;

pub const CELL: &str = "cel_01m8qedc00e008000000000001";
pub const KEY: &str = "01890000-0000-7000-8000-000000000001";
pub const OTHER_KEY: &str = "01890000-0000-7000-8000-000000000002";
pub const THIRD_KEY: &str = "01890000-0000-7000-8000-000000000003";
pub const RACE_KEY: &str = "01890000-0000-7000-8000-000000000004";

/// The documents of one open product with a fee and no limit.
pub fn lists() -> [(&'static str, &'static str, &'static str); 3] {
    [
        (
            "fees",
            "std",
            r#"{"code":"std","version":1,"effectiveFrom":"2026-01-01T00:00:00.000Z","rules":[{"code":"p2p","currency":"ETB","when":[{"fact":"movement_type","in":["p2p_transfer"]}],"charges":[{"code":"transfer","kind":"fixed","amount":500,"payer":"source"}],"giveBack":"full"}]}"#,
        ),
        (
            "limits",
            "std",
            r#"{"code":"std","version":1,"effectiveFrom":"2026-01-01T00:00:00.000Z","limits":[],"ownGroups":[],"ownCurrency":"ETB"}"#,
        ),
        (
            "products",
            "main",
            r#"{"code":"main","names":{"en":"Main"},"currency":"ETB","movementTypes":["p2p_transfer"],"channels":["app"],"levels":["level1","level2"],"open":true,"fees":"std","limits":"std"}"#,
        ),
    ]
}

/// The code in the body of a refusal.
pub fn code(body: &Value) -> String {
    let said = body["message"].as_str().unwrap_or("{}");
    let said: Value = serde_json::from_str(said).unwrap_or(Value::Null);
    said["code"].as_str().unwrap_or("none").to_owned()
}

struct AnyRules;

impl Compile for AnyRules {
    fn compile(&self, _: &Documents) -> Result<Rulebook, String> {
        Ok(Rulebook::new())
    }
}

/// Every customer has the second level once somebody has asked.
#[derive(Default)]
struct Asked(Mutex<BTreeSet<PartyId>>);

impl Levels for Asked {
    fn learn<'a>(&'a self, party: PartyId, _: &'a str) -> Learned<'a> {
        self.0.lock().unwrap().insert(party);
        Box::pin(std::future::ready(()))
    }

    fn level(&self, party: PartyId) -> Option<u8> {
        self.0.lock().unwrap().contains(&party).then_some(2)
    }
}

struct NoStops;

impl wallets::Stops for NoStops {
    fn holds<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: &'t wallets::About,
    ) -> Work<'t, Option<bool>, DbError> {
        Box::pin(async { Ok(Some(false)) })
    }
}

/// An address below those that the system gives to outgoing connections.
pub fn free() -> SocketAddr {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let first = u16::try_from(std::process::id() % 200).unwrap() * 100;
    loop {
        let port = 12_000 + (first + NEXT.fetch_add(1, Ordering::Relaxed)) % 20_000;
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return SocketAddr::from(([127, 0, 0, 1], port));
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// The program; it stops hard when this is dropped.
pub struct Running(
    Option<(
        tokio::sync::oneshot::Sender<()>,
        std::thread::JoinHandle<()>,
    )>,
);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some((stop, thread)) = self.0.take() {
            drop(stop);
            drop(thread.join());
        }
    }
}

pub struct World {
    pub db: TestDb,
    folder: PathBuf,
    authority: Authority,
    configured: Configured,
    _watch: Option<crate::harness::Running>,
    reader: Arc<Reader>,
    settings: Settings,
    at: [SocketAddr; 4],
    health: [SocketAddr; 4],
}

pub fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part,
    }
}

/// The keys that `configured.rs` signs with.
fn trusted() -> KeyList {
    let text = |seed: u8| {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
        pair.public_key().as_ref().to_vec()
    };
    let staff = |last: u8, seed| {
        let of = (
            format!("stf_01jv000000e00800000000000{last}"),
            "k1".to_owned(),
        );
        (of, text(seed))
    };
    KeyList {
        cell: Cell {
            id: CellId::parse(CELL).unwrap(),
            institution: "ins_01m8qedc00e008000000000001".to_owned(),
            environment: "test".to_owned(),
        },
        keys: [staff(2, 8), staff(3, 9)].into(),
        release_line: text(7),
        loosen_wait: Duration::from_secs(60),
    }
}

impl World {
    pub async fn new(watched: bool) -> Self {
        let kit = [
            kit_request::PASS_MIGRATION,
            kit_record::RECORD_MIGRATION,
            kit_request::COPIES_MIGRATION,
            kit_program::applied::APPLIED_MIGRATION,
        ];
        let modules = [
            ledger::MIGRATIONS,
            pricing_limits::MIGRATIONS,
            wallets::MIGRATIONS,
            movement::MIGRATIONS,
            settlement::MIGRATIONS,
        ];
        let all: Vec<_> = kit.into_iter().chain(modules.concat()).collect();
        let db = TestDb::new(&all).await;
        for schema in ["ledger", "wallet", "pricing", "settlement"] {
            let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
            let cause = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
                '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
            db.psql("postgres", &["BEGIN", cause, &limit, "COMMIT"])
                .unwrap();
        }
        let name = db.ask("SELECT current_database()");
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&name);
        std::fs::create_dir_all(folder.join("keys")).unwrap();
        let authority = Authority::new();
        let engine = Part::home(Module::Ledger).unwrap();
        let own = authority.issue(&[&home(engine).identity(engine)], NOW);
        authority.folder(&folder.join("certificates"), &own);
        // Without the stop orders of the watch a program changes nothing.
        let (watch, orders) = if watched {
            let (watch, at, key) = crate::watch::serve(&db, &folder.join("watch"), &authority);
            std::fs::write(folder.join("keys/watch"), key).unwrap();
            (Some(watch), format!("watch.address = {at}\n"))
        } else {
            (None, String::new())
        };
        let (configured, _) = Configured::new(&folder, &authority, "").await;
        let pack = Pack::read(&std::fs::read(folder.join("pack.json")).unwrap()).unwrap();
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let trust = Arc::new(trusted());
        let reader = Arc::new(Reader::empty(pack, Arc::new(AnyRules), clock, trust));
        let (at, health) = ([(); 4].map(|()| free()), [(); 4].map(|()| free()));
        let place = folder.to_str().unwrap();
        let mut file = format!(
            "cell.id = {CELL}\ncell.environment = test\nserver.listen = {}\n\
             server.health = {}\nserver.shutdownGrace = 5s\ndatabase.address = 127.0.0.1:1\n\
             database.name = {name}\ncertificates.folder = {place}/certificates\n\
             keys.folder = {place}/keys\n{orders}institution = ins_01jv000000e008000000000001\n\
             events.receivers = messages {}\n",
            free(),
            free(),
            // Nobody listens there.
            free(),
        );
        for (of, module) in ["ledger", "wallets", "pricing", "settlement"]
            .iter()
            .enumerate()
        {
            writeln!(file, "{module}.listen = {}", at[of]).unwrap();
            writeln!(file, "{module}.health = {}", health[of]).unwrap();
        }
        let path = folder.join("engine.conf");
        std::fs::write(&path, file).unwrap();
        let known: Vec<&'static str> = COMMON.into_iter().chain(KEYS).collect();
        Self {
            settings: Settings::load(&path, &known).unwrap(),
            db,
            folder,
            authority,
            configured,
            _watch: watch,
            reader,
            at,
            health,
        }
    }

    /// Takes a release with these values and documents.
    pub fn follow(&self, values: &str, documents: &[(&str, &str, &str)]) {
        self.configured.release_with(values, documents);
        let newer = self.configured.after(self.reader.snapshot().number);
        self.reader.follow(&newer).unwrap();
        // Only an answer with nothing newer says that this is the newest.
        let newer = self.configured.after(self.reader.snapshot().number);
        self.reader.follow(&newer).unwrap();
        assert!(self.reader.ready());
    }

    pub fn clearing(&self, clock: Arc<dyn Clock>) -> Clearing {
        Clearing {
            reader: self.reader.clone(),
            clock,
            currency: Currency::parse("ETB").unwrap(),
            holdings: self.holdings(),
        }
    }

    /// The ledger and the wallets over it, signed in as the program.
    pub fn holdings(&self) -> Holdings {
        let (clock, random): (Arc<dyn Clock>, _) = (Arc::new(SystemClock), Arc::new(SystemRandom));
        let zone = BusinessZone::parse("Africa/Addis_Ababa").unwrap();
        let closing = ClosingTime::parse("00:00").unwrap();
        let chart = ledger::Settings::new(ledger::Chart::standard(), zone, closing);
        let ledger = ledger::Ledger::new(
            clock.clone(),
            random.clone(),
            Arc::new(Arc::new(chart)),
            Arc::new(ledger::EventOutbox),
        );
        let wallets = wallets::Wallets::new(
            ledger.clone(),
            clock,
            random.clone(),
            Arc::new(wallets::Settings::new(vec![
                Currency::parse("ETB").unwrap(),
            ])),
            Arc::new(wallets::EventOutbox),
            Arc::new(NoStops),
        )
        .with_levels(Arc::new(wallets::CellLevel::Normal));
        Holdings {
            database: self.db.open("engine", LIMITS),
            random,
            ledger,
            wallets,
        }
    }

    pub fn prices(&self) -> Prices {
        let home = PlaceRules {
            zone: LocalZone::named("Africa/Addis_Ababa").unwrap(),
            taxes: Vec::new(),
            limits: Vec::new(),
            fees_max: Vec::new(),
            fees_not_above: Vec::new(),
            increase_notice_days: 0,
            raise_delay_hours: 24,
        };
        Prices {
            reader: self.reader.clone(),
            currency: Currency::parse("ETB").unwrap(),
            home: Arc::new(move |_| Some(home.clone())),
            levels: Arc::new(Asked::default()),
        }
    }

    /// Books an amount between two accounts of a party, from the first to the second.
    pub async fn book(&self, party: &str, debit: &str, credit: &str, units: i64) {
        let Holdings {
            database, ledger, ..
        } = self.holdings();
        let word = |text: &str| kit_contract::Code::parse(text).unwrap();
        let currency = Currency::parse("ETB").unwrap();
        let mut ctx = kit_testdb::context(&database, "movement");
        let today = BusinessZone::parse("Africa/Addis_Ababa").unwrap();
        let midnight = ClosingTime::parse("00:00").unwrap();
        let today = today.business_date(SystemClock.now(), midnight).unwrap();
        let movement_id = kit_ids::MovementId::new(&SystemClock, &SystemRandom);
        let cause = kit_db::Cause::operation("ledger.Test");
        let booked = ctx.transaction(cause, async |tx| {
            while ledger.turn_day(tx, today).await?.is_some() {}
            let mut lines = Vec::new();
            for (code, side) in [
                (debit, ledger::LedgerSide::Debit),
                (credit, ledger::LedgerSide::Credit),
            ] {
                let request = ledger::OpenAccountRequest {
                    code: word(code),
                    currency,
                    owner_ref: Some(kit_contract::EntityRef::parse(party).unwrap()),
                    policy: None,
                    overdraft_limit: None,
                    busy: false,
                };
                lines.push(ledger::LedgerPostingLine {
                    account_id: ledger.open_account(tx, &request).await?.account.id,
                    side,
                    amount: kit_money::Money::new(currency, units),
                });
            }
            let posting = ledger::LedgerPosting {
                source_key: word(&movement_id.to_string()),
                movement_id,
                rule: word("transfer:1"),
                kind: word("transfer"),
                reverses: None,
                business_date: None,
                value_date: None,
                lines,
                captures: Vec::new(),
            };
            ledger.post(tx, &ledger::PostRequest { posting }).await?;
            Ok::<_, ledger::Fault>(())
        });
        Box::pin(booked).await.unwrap();
    }

    /// The modules as the engine composes them, serving.
    pub async fn serve(&self) -> Running {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let random = Arc::new(SystemRandom);
        let Holdings {
            ledger, wallets, ..
        } = self.holdings();
        let outbox = Arc::new(pricing_limits::EventOutbox);
        let made = Made {
            ledger,
            wallets,
            pricing: PricingModule::new(clock.clone(), Arc::new(self.prices()), outbox),
            settlement: SettlementModule::new(
                clock.clone(),
                random.clone(),
                Arc::new(self.clearing(clock)),
            ),
        };
        let books = Books::read(&self.settings, "engine").unwrap();
        assert_eq!(books.ports().count(), KEYS.len());
        let database = self.db.open("engine", LIMITS);
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        // A runtime of its own: when it ends, everything of the program ends at once.
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async {
                tokio::select! {
                    ended = Box::pin(books.serve(made, database, random)) => ended.unwrap(),
                    _ = stopped => {}
                }
            });
            runtime.shutdown_background();
        });
        let running = Running(Some((stop, thread)));
        for address in self.health {
            for _ in 0..200 {
                if tokio::net::TcpStream::connect(address).await.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
        // The first stop orders have to be read before a change passes.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        running
    }

    /// The status and body of a call of the program of a module; 0 for a connection that ended.
    pub async fn ask(
        &self,
        from: Module,
        (to, service): (Module, &'static str),
        operation: &str,
        key: Option<&str>,
        body: &Value,
    ) -> (u16, Value) {
        let own = Part::home(from).unwrap();
        let engine = Part::home(to).unwrap();
        let identity = self.authority.issue(&[&home(own).identity(own)], NOW);
        let folder = self.folder.join(own.name().replace('/', "-"));
        let source = Arc::new(FolderSource::new(self.authority.folder(&folder, &identity)));
        let at = match to {
            Module::Ledger => self.at[0],
            Module::Wallets => self.at[1],
            Module::Settlement => self.at[3],
            _ => self.at[2],
        };
        let target = Target {
            part: engine,
            address: at,
            service,
            boundaries: kit_flow::Boundaries::default(),
        };
        let headers: Vec<_> = key.map(|key| ("wallet-key", key)).into_iter().collect();
        let body = body.to_string();
        let request = Request {
            operation,
            module: Some(from),
            purpose: from.purposes().first().copied().unwrap_or(""),
            body: body.as_bytes(),
            time: Duration::from_secs(10),
            headers: &headers,
        };
        let answer = client::call(source, home(own), &target, request, Arc::new(SystemClock)).await;
        answer.map_or((0, Value::Null), |answer| {
            let body = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
            (answer.status, body)
        })
    }
}
