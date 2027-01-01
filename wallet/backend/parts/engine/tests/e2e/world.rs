// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database, the signed releases and pack, the server of configuration and the programs.

use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::checks::Documents;
use configuration::sign::{Cell, Changes, Outcome, Pending, Proposal, Unreachable};
use configuration::{Compile, Configuration, Reader, Rulebook};
use kit_contract::Module;
use kit_ids::{CellId, Clock, StaffChangeId, SystemClock, SystemRandom};
use kit_program::applied::APPLIED_MIGRATION;
use kit_program::client::{self, Request, Target};
use kit_program::config::Settings;
use kit_program::part::{COMMON, Common, Offer, context};
use kit_program::tls::FolderSource;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, Home, PASS_MIGRATION, Part};
use kit_testdb::TestDb;
use proofs::Env;

use crate::authority::{Authority, NOW};
use crate::seed::{risk_release, seed};

pub const CELL: &str = "cel_01m8qedc00e008000000000001";
pub const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";
pub(crate) const AUTHOR: &str = "stf_01m8qedc00e008000000000019";
pub(crate) const SIGNERS: [(&str, u8); 2] = [
    ("stf_01m8qedc00e008000000000011", 11),
    ("stf_01m8qedc00e008000000000012", 12),
];
pub(crate) const AT: &str = "2026-01-01T00:00:00.000Z";
pub const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
pub const CURRENCY: &str = "ETB";
const CONFIG: Part = Part::Own("staff", Module::Configuration);

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

pub fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part,
    }
}

pub fn part(module: Module) -> Part {
    Part::home(module).unwrap()
}

fn free() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

pub struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// Every rule of these documents counts for nothing here: the server only hands them on.
struct AnyRules;

impl Compile for AnyRules {
    fn compile(&self, _: &Documents) -> Result<Rulebook, String> {
        Ok(Rulebook::new())
    }
}

struct NoChanges;

impl Changes for NoChanges {
    fn prepare(&self, _: Proposal) -> Pending<'_, StaffChangeId> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
    fn outcome(&self, _: StaffChangeId) -> Pending<'_, Outcome> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
}

pub struct World {
    pub db: TestDb,
    pub folder: PathBuf,
    pub authority: Authority,
    pub engine_at: SocketAddr,
    engine_health: SocketAddr,
    pub config_at: SocketAddr,
    pub risk_at: SocketAddr,
    risk_health: SocketAddr,
    pub people_at: SocketAddr,
    people_health: SocketAddr,
    pub database: String,
}

/// The pack with the taxes `tide_tax` and `service_tax` of the pack `xt` in place of its own.
fn two_taxes(pack: &str) -> String {
    let taxes = |text: &str| -> Option<serde_json::Value> {
        let pack: serde_json::Value = serde_json::from_str(text).unwrap();
        let groups = pack["groups"].as_object().unwrap();
        let mut entries = groups.values().flat_map(|group| group.as_array().unwrap());
        let found = entries.find(|entry| entry["key"] == "taxes.list");
        found.map(|entry| entry["value"].clone())
    };
    let at = format!(
        "{}/../../../countries/xt/pack.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let other = taxes(&std::fs::read_to_string(at).unwrap()).unwrap();
    let mut two = other.as_array().unwrap()[..2].to_vec();
    // The reader of packs knows the payer `source` of the pack `xt` as `buyer`.
    for tax in &mut two {
        if tax["payer"] == "source" {
            tax["payer"] = "buyer".into();
        }
    }
    let two = serde_json::Value::from(two);
    let mut own: serde_json::Value = serde_json::from_str(pack).unwrap();
    for group in own["groups"].as_object_mut().unwrap().values_mut() {
        for entry in group.as_array_mut().unwrap() {
            if entry["key"] == "taxes.list" {
                entry["value"] = two.clone();
            }
        }
    }
    own.to_string()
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

impl World {
    pub async fn new() -> Self {
        let kit = [
            PASS_MIGRATION,
            RECORD_MIGRATION,
            COPIES_MIGRATION,
            APPLIED_MIGRATION,
        ];
        let modules = [
            ledger::MIGRATIONS,
            pricing_limits::MIGRATIONS,
            wallets::MIGRATIONS,
            movement::MIGRATIONS,
            risk::MIGRATIONS,
            configuration::MIGRATIONS,
            parties::MIGRATIONS,
            consent::MIGRATIONS,
        ];
        let all: Vec<_> = kit.into_iter().chain(modules.concat()).collect();
        let db = TestDb::new(&all).await;
        seed(&db);
        let folder =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(db.ask("SELECT current_database()"));
        std::fs::create_dir_all(&folder).unwrap();
        let world = Self {
            database: database_address(),
            db,
            folder,
            authority: Authority::new(),
            engine_at: free(),
            engine_health: free(),
            config_at: free(),
            risk_at: free(),
            risk_health: free(),
            people_at: free(),
            people_health: free(),
        };
        world.files();
        risk_release(&world.db);
        world.serve_configuration();
        world
    }

    /// The certificate folder of a part, issued by the one authority.
    pub fn certificates(&self, of: Part) -> PathBuf {
        let identity = self.authority.issue(&[&home(of).identity(of)], NOW);
        let folder = self
            .folder
            .join(format!("tls-{}", of.name().replace('/', "-")));
        self.authority.folder(&folder, &identity)
    }

    fn files(&self) {
        let keys = self.folder.join("keys");
        std::fs::create_dir_all(&keys).unwrap();
        let key = "07".repeat(32);
        // The purposes for which the engine reads the masked view of a person.
        let lines = ["Quote", "Submit", "DecideApproval"]
            .map(|p| format!("party.GetMasked movement movement.{p} 100000 party\n"));
        let purposes = format!("instances 1\n{}", lines.concat());
        std::fs::write(keys.join("purposes"), purposes).unwrap();
        std::fs::write(keys.join("persons"), format!("1 {key}\n")).unwrap();
        std::fs::write(keys.join("module"), format!("mark {key}\nseal {key}\n")).unwrap();
        std::fs::write(keys.join("chain"), format!("chain-1 {key}\n")).unwrap();
        std::fs::write(keys.join("instruction"), format!("instruction-1 {key}\n")).unwrap();
        let release = hex(pair(7).public_key().as_ref());
        let mut trust = format!("release-line {release}\nloosen-wait 60\n");
        for (signer, seed) in SIGNERS {
            let key = hex(pair(seed).public_key().as_ref());
            let _ = writeln!(trust, "staff {signer} key1 {key}");
        }
        std::fs::write(keys.join("trust"), trust).unwrap();
        for (file, country) in [("pack.json", "xv"), ("base.json", "xb")] {
            let from = format!(
                "{}/../../../countries/{country}/pack.json",
                env!("CARGO_MANIFEST_DIR")
            );
            // The made-up currency of the example country is none that money can be in.
            let text = std::fs::read_to_string(from).unwrap();
            let text = text.replace("minor:XUS", "minor:ETB");
            // The business day of the ledger needs a zone with a name.
            let bytes = text.replace("<-04>4", "America/La_Paz");
            // Two taxes of the pack `xt`, so that each has its own account.
            let taxes = two_taxes(&bytes);
            // A transfer has a fee in this test, so that its tax has a line.
            let bytes = taxes
                .replace("\"p2p_transfer\":\"0\"", "\"p2p_transfer\":\"1000\"")
                .into_bytes();
            let signature = hex(pair(7).sign(&bytes).as_ref());
            std::fs::write(self.folder.join(file), bytes).unwrap();
            std::fs::write(self.folder.join(format!("{file}.sig")), signature).unwrap();
        }
    }

    fn settings(&self, of: Part, listen: SocketAddr, health: SocketAddr, more: &str) -> PathBuf {
        let at = self.folder.to_str().unwrap();
        let certificates = self.certificates(of);
        let name = self.db.ask("SELECT current_database()");
        let file = format!(
            "cell.id = {CELL}\ncell.environment = test\nserver.listen = {listen}\n\
             server.health = {health}\nserver.shutdownGrace = 5s\ndatabase.address = {}\n\
             database.name = {name}\ncertificates.folder = {}\nkeys.folder = {at}/keys\n\
             institution = {INSTITUTION}\n{more}",
            self.database,
            certificates.display(),
        );
        let path = self
            .folder
            .join(format!("{}.conf", of.name().replace('/', "-")));
        std::fs::write(&path, file).unwrap();
        path
    }

    /// The module configuration, served in this process over TLS.
    fn serve_configuration(&self) {
        let path = self.settings(CONFIG, self.config_at, free(), "");
        let folder = self.folder.clone();
        // A thread of its own: the server lives as long as the test.
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(Box::pin(configuration_server(path, folder)));
        });
    }
    fn start(binary: &Path, conf: &Path, health: SocketAddr) -> Running {
        let log = conf.with_extension("log");
        let file = std::fs::File::create(&log).unwrap();
        let mut child = Command::new(binary)
            .arg(conf)
            .env_clear()
            .stdout(Stdio::null())
            .stderr(Stdio::from(file))
            .spawn()
            .map(Running)
            .unwrap();
        for _ in 0..400 {
            if let Ok(mut socket) = TcpStream::connect(health) {
                drop(socket.set_read_timeout(Some(Duration::from_secs(5))));
                let mut answer = String::new();
                drop(socket.write_all(b"GET /readyz HTTP/1.1\r\nhost: a\r\n\r\n"));
                drop(socket.read_to_string(&mut answer));
                if answer.starts_with("HTTP/1.1 200") {
                    return child;
                }
            }
            if child.0.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("not ready: {}", std::fs::read_to_string(log).unwrap());
    }

    pub fn start_engine(&self) -> Running {
        let at = self.folder.to_str().unwrap();
        let more = format!(
            "cell.institution = {INSTITUTION}\npack.file = {at}/pack.json\n\
             pack.base = {at}/base.json\nengine.currency = {CURRENCY}\n\
             risk.address = {}\nconfiguration.address = {}\npeople.address = {}\n",
            self.risk_at, self.config_at, self.people_at
        );
        let conf = self.settings(
            part(Module::Movement),
            self.engine_at,
            self.engine_health,
            &more,
        );
        let binary = Path::new(env!("CARGO_BIN_EXE_wallet-engine"));
        Self::start(binary, &conf, self.engine_health)
    }

    pub fn start_risk(&self) -> Running {
        let built = Command::new(env!("CARGO"))
            .args(["build", "--offline", "-p", "risk-part"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .unwrap();
        assert!(built.success());
        let more = format!("risk.currency = {CURRENCY}\nrisk.homeCountry = XV\n");
        let conf = self.settings(part(Module::Risk), self.risk_at, self.risk_health, &more);
        let binary = Path::new(env!("CARGO_BIN_EXE_wallet-engine")).with_file_name("risk-program");
        Self::start(&binary, &conf, self.risk_health)
    }

    pub fn start_people(&self) -> Running {
        let built = Command::new(env!("CARGO"))
            .args(["build", "--offline", "-p", "people-part"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .unwrap();
        assert!(built.success());
        let more = format!("consent.listen = {}\nconsent.health = {}\n", free(), free());
        let conf = self.settings(
            part(Module::Parties),
            self.people_at,
            self.people_health,
            &more,
        );
        let binary = Path::new(env!("CARGO_BIN_EXE_wallet-engine")).with_file_name("people");
        Self::start(&binary, &conf, self.people_health)
    }

    /// The status of a call of a part to the engine.
    pub async fn ask(&self, from: Part, module: Module, operation: &str) -> Option<u16> {
        let source = Arc::new(FolderSource::new(self.certificates(from)));
        let target = Target {
            part: part(Module::Movement),
            address: self.engine_at,
            service: "wallet.v1.MovementService",
            boundaries: kit_flow::Boundaries::default(),
        };
        let request = Request {
            operation,
            module: Some(module),
            purpose: module.purposes().first().copied().unwrap_or(""),
            body: b"{}",
            time: Duration::from_secs(10),
            headers: &[],
        };
        let answer =
            client::call(source, home(from), &target, request, Arc::new(SystemClock)).await;
        answer.ok().map(|answer| answer.status)
    }
}

async fn configuration_server(path: PathBuf, folder: PathBuf) {
    let settings = Settings::load(&path, &COMMON).unwrap();
    let common = Common::read(&settings, CONFIG, "staff").unwrap();
    let random = Arc::new(SystemRandom);
    let database = common.database(random.as_ref()).unwrap();
    let cell = Cell {
        id: CellId::parse(CELL).unwrap(),
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    };
    let list = engine_part::trust(&folder.join("keys"), cell).unwrap();
    let pack =
        configuration::pack::Pack::read(&std::fs::read(folder.join("base.json")).unwrap()).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let mut ctx = context(&database, random.as_ref(), "configuration").unwrap();
    let reader = Reader::start(
        &mut ctx,
        pack,
        Arc::new(AnyRules),
        clock.clone(),
        Arc::new(list),
    )
    .await
    .unwrap();
    let reader = Arc::new(reader);
    let module = Arc::new(Configuration::new(
        reader.clone(),
        clock,
        random.clone(),
        Arc::new(NoChanges),
    ));
    let refresh = {
        let (database, random) = (database.clone(), random.clone());
        async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let mut ctx = context(&database, random.as_ref(), "configuration").unwrap();
                drop(reader.refresh(&mut ctx).await);
            }
        }
    };
    let offer = Offer {
        database,
        module: configuration::Storage,
        service: "wallet.v1.ConfigService",
        operations: configuration::OPERATIONS,
        door: move |host| configuration::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, refresh))
        .await
        .unwrap();
}
