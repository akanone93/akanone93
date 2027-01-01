// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use configuration::sign::{Cell, KeyList};
use connectors::{ConnectorError, ConnectorModule, Ports as _, Signed, Storage, Trust};
use kit_contract::{Code, Module, Refusal};
use kit_db::{Context, Principal};
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::alerts::Alerts;
use kit_program::ask::OnWork;
use kit_program::config::{ConfigFault, Settings};
use kit_program::jobs::{Jobs, done};
use kit_program::part::{COMMON, Common, Offer, hex};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;
use proofs::Word as _;
use standing::{Chosen, KEYS, Live, Standing};
use tokio::task::JoinSet;

use crate::chosen::{Told, told};
use crate::ports::{Absent, nobody};
use crate::release::{self, Loaded, Release};
use crate::remote::{Remote, pair};

/// The calls and messages that one round of a job takes.
const PAGE: i64 = 100;
/// How long a step of the registration waits before it is tried again.
const AGAIN: Duration = Duration::from_millis(500);
/// The time between two health checks of a test cell without a release of settings.
const CHECK: Duration = Duration::from_secs(2);

pub(crate) struct Connector {
    common: Common,
    standing: Option<Standing>,
    institution: String,
    /// The release file and the address of the program of each of its connectors; without them
    /// the part holds no connector.
    release: Option<(PathBuf, BTreeMap<String, SocketAddr>)>,
}

/// The addresses `<connector>=<address>`, separated by one space. One that is named twice, and
/// two programs at one address, are refused.
fn addresses(text: &str) -> Option<BTreeMap<String, SocketAddr>> {
    let mut found = BTreeMap::new();
    for one in text.split(' ') {
        let (name, address) = one.split_once('=')?;
        let address: SocketAddr = address.parse().ok()?;
        let taken = name.is_empty() || found.values().any(|known| *known == address);
        if taken || found.insert(name.to_owned(), address).is_some() {
            return None;
        }
    }
    Some(found)
}

/// The file `content` in the folder of keys: the key of the hashes of contents, 64 hex digits.
fn content_key(folder: &Path) -> Option<[u8; 32]> {
    let text = std::fs::read_to_string(folder.join("content")).ok()?;
    let bytes = hex(text.strip_suffix('\n').unwrap_or(&text))?;
    <[u8; 32]>::try_from(bytes).ok()
}

/// The connectors with their programs, their release and the keys that prove it.
struct Reached {
    connectors: Vec<(Remote, Loaded)>,
    signed: Signed,
    signers: Arc<KeyList>,
}

impl Connector {
    /// The values of the release in force, which this program then follows.
    async fn told(&mut self, random: &Arc<dyn Random>) -> Result<Live<Told>, StartFault> {
        let Some(standing) = self.standing.take() else {
            return Ok(Live::fixed(Told {
                settings: Arc::new(connectors::Settings::default()),
                check: CHECK,
            }));
        };
        let alerts = self.common.alerts(Module::Connectors, random)?;
        let standing = Arc::new(standing);
        let begun = standing.begin(&mut self.common, Module::Connectors, &alerts);
        begun.await?;
        let register = include_str!("../../../../registers/settings/connectors.json");
        let make = |chosen: &Chosen, _: &standing::Release| Ok(told(chosen)?);
        Live::new(standing, register, alerts, make)
    }

    /// The connectors of the release file. A file without its signatures, a foreign one, a
    /// connector without an address or under the name of another program and a simulator in
    /// `live` end the start.
    fn reached(&self, cell: &Cell) -> Result<Option<Reached>, StartFault> {
        let Some((file, addresses)) = &self.release else {
            return Ok(None);
        };
        let copy = Cell {
            id: cell.id,
            institution: cell.institution.clone(),
            environment: cell.environment.clone(),
        };
        let signers = release::trust(&self.common.keys, copy)
            .ok_or(StartFault::Keys("the list of trusted keys"))?;
        let Release { signed, connectors } = release::load(file, &signers)
            .ok_or(StartFault::Keys("the release of the connectors"))?;
        if connectors.len() != addresses.len() {
            return Err(StartFault::Serve("an address for each connector"));
        }
        let home = self.common.home;
        let mut reached = Vec::new();
        for loaded in connectors {
            let registration = &loaded.registration;
            let id = &registration.connector_id;
            let address = addresses
                .get(id)
                .ok_or(StartFault::Serve("an address for each connector"))?;
            let (part, gate) = pair(home, id, &registration.program, &registration.gate)
                .ok_or(StartFault::Serve("the names of a program and its gate"))?;
            let remote = Remote {
                source: self.common.source()?,
                home,
                address: *address,
                part,
                gate,
                connector: id.clone(),
                version: signed.content.release.clone(),
                boundaries: kit_flow::Boundaries::default(),
            };
            let simulator = loaded.simulator || remote.is_sample();
            if home.env == proofs::Env::Live && simulator {
                return Err(StartFault::Serve("a simulator is refused in `live`"));
            }
            reached.push((remote, loaded));
        }
        Ok(Some(Reached {
            connectors: reached,
            signed,
            signers: Arc::new(signers),
        }))
    }
}

/// The refusal with the names of the checks that failed.
fn reason(refusal: &Refusal<ConnectorError>) -> String {
    let Refusal::Module(ConnectorError::ConnectorDocumentInvalid { findings }) = refusal else {
        return format!("{refusal:?}");
    };
    let names: Vec<&str> = findings.iter().map(Code::as_str).collect();
    format!("{refusal:?}: {}", names.join(" "))
}

/// Says on the standard error output why a connector is not in use yet, once for every reason. A
/// refusal names the checks that failed and nothing of the settings.
fn tell(connector: &str, why: String, told: &mut String) {
    if why != *told {
        let line = serde_json::json!({"kind": "connector", "name": connector, "waits": why});
        drop(std::io::Write::write_fmt(
            &mut std::io::stderr(),
            format_args!("{line}\n"),
        ));
        *told = why;
    }
}

/// Hands one program its configuration, takes over its registration and then checks its health
/// for as long as the program runs. What fails is tried again.
async fn kept(
    module: Arc<ConnectorModule>,
    ports: Arc<Absent>,
    (remote, loaded): (Remote, Loaded),
    signed: Arc<Signed>,
) {
    let id = &loaded.registration.connector_id;
    let mut told = String::new();
    loop {
        let why = if remote.configure(&loaded.document).await {
            let mut ctx = ports.context();
            let taken = module.register(&mut ctx, &loaded.registration, loaded.r#use, &signed);
            match taken.await {
                Ok(()) => break,
                Err(refusal) => reason(&refusal),
            }
        } else {
            "the program takes no configuration".to_owned()
        };
        tell(id, why, &mut told);
        tokio::time::sleep(AGAIN).await;
    }
    loop {
        // A program that was started again holds nothing until it is told.
        remote.configure(&loaded.document).await;
        let mut ctx = ports.context();
        // A check that fails leaves the health as it is, and the next one tries again.
        drop(module.check(&mut ctx, id).await);
        tokio::time::sleep(ports.told.now().check).await;
    }
}

/// Keeps every connector. A program that does not answer holds up no other one.
async fn register(module: Arc<ConnectorModule>, ports: Arc<Absent>, reached: Option<Reached>) {
    let mut all = JoinSet::new();
    if let Some(reached) = reached {
        let signed = Arc::new(reached.signed);
        for one in reached.connectors {
            let (module, ports, signed) = (module.clone(), ports.clone(), signed.clone());
            all.spawn(OnWork::taken_along(kept(module, ports, one, signed)));
        }
    }
    while all.join_next().await.is_some() {}
    std::future::pending::<()>().await;
}

/// The module, the connectors of this program and whom an alarm reaches.
type Known = (Arc<ConnectorModule>, Arc<Vec<String>>, Alerts);

/// Sends what is due and waits until each call is stored, so that the next round finds none of
/// them on its way.
async fn sent(module: &ConnectorModule, ctx: &mut Context) -> Result<(), Refusal<ConnectorError>> {
    let mut running = module.send_due(ctx, PAGE).await?;
    while running.join_next().await.is_some() {}
    Ok(())
}

/// The jobs of the register: without them nothing that was stored leaves, no outcome is asked
/// for, and an operation that was blocked once stays blocked.
fn work(jobs: Jobs, known: &Known) -> Result<impl Future<Output = ()> + Send, StartFault> {
    Ok(kit_program::jobs!(jobs, known;
        recover => |ctx| done(Box::pin(known.0.recover(&mut ctx, PAGE)).await);
        send_due => |ctx| done(sent(&known.0, &mut ctx).await);
        enquire_due => |ctx| done(Box::pin(known.0.enquire_due(&mut ctx, PAGE)).await);
        hand_callbacks => |ctx| done(Box::pin(known.0.hand_callbacks(&mut ctx, PAGE)).await);
        probe => |ctx| {
            let mut all = Ok(());
            for connector in known.1.iter() {
                all = all.and(known.0.probe(&mut ctx, connector).await);
            }
            done(all)
        };
        watch_credentials => |ctx| {
            let mut all = Ok(());
            for connector in known.1.iter() {
                all = all.and(known.0.watch_credentials(&mut ctx, connector).await);
            }
            done(all)
        };
        not_handed_over => |ctx| {
            let found = known.0.not_handed_over(&mut ctx, 1).await;
            if found.as_ref().is_ok_and(|calls| !calls.is_empty()) {
                known.2.raise("connectors.NotHandedOver");
            }
            done(found)
        };
    ))
}

impl Program for Connector {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let own = ["cell.institution", "release.file", "programs"];
        let known: Vec<&str> = COMMON.iter().copied().chain(own).chain(KEYS).collect();
        let settings = Settings::load(&path, &known)?;
        let invalid = ConfigFault::Invalid("module", "a module with a part");
        let part = Part::home(Module::Connectors).ok_or(invalid)?;
        let common = Common::read(&settings, part, "connector")?;
        Ok(Self {
            standing: Standing::given(&settings, &common)?,
            common,
            institution: settings.text("cell.institution")?.to_owned(),
            release: match settings.text("release.file") {
                Ok(_) => Some((
                    settings.path("release.file")?,
                    addresses(settings.text("programs")?)
                        .ok_or(ConfigFault::Invalid("programs", "connector=address ..."))?,
                )),
                Err(_) => None,
            },
        })
    }

    fn rules(&self) -> Rules {
        let followed = self.standing.as_ref().map_or(&[][..], Standing::files);
        let mut files = followed.to_vec();
        if let Some((file, _)) = &self.release {
            files.extend([file.clone(), release::signature(file)]);
        }
        let mut rules = self.common.rules(&files);
        if let Some(network) = &mut rules.network {
            network
                .connect
                .extend(self.standing.iter().map(Standing::port));
            let programs = self
                .release
                .iter()
                .flat_map(|(_, programs)| programs.values());
            network.connect.extend(programs.map(SocketAddr::port));
        }
        rules
    }

    async fn serve(mut self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let key = content_key(&self.common.keys)
            .ok_or(StartFault::Keys("the key of the hashes of contents"))?;
        let database = self.common.database(random.as_ref())?;
        self.common
            .check(Storage, &database, random.as_ref(), connectors::QUERIES)
            .await?;
        let told = self.told(&random).await?;
        let home = self.common.home;
        let cell = Cell {
            id: home.cell,
            institution: self.institution.clone(),
            environment: home.env.write(),
        };
        let reached = self.reached(&cell)?;
        let signers = match &reached {
            Some(reached) => reached.signers.clone(),
            None => Arc::new(nobody(cell)),
        };
        let trust = Trust {
            cell: proofs::CellId::read(&home.cell.to_string())
                .map_err(|_| StartFault::Serve("the cell"))?,
            env: home.env,
            engine: home.identity(Part::Shared("engine")),
            part: home.identity(home.part),
            watch: home.identity(Part::Shared("watch")),
            guard: home.identity(Part::Shared("guard")),
            keys: proofs::Keys::new(Vec::new())
                .map_err(|_| StartFault::Keys("the keys of statements"))?,
        };
        let alerts = self.common.alerts(Module::Connectors, &random)?;
        self.common
            .delivers::<connectors::ConnectorEvent>(&database, &alerts)?;
        let ports = Absent {
            told,
            alerts: alerts.clone(),
            database: database.clone(),
            random: random.clone(),
            principal: Principal::parse("program")
                .map_err(|_| StartFault::Serve("the principal"))?,
            signers,
            trust: Arc::new(trust),
            reached: reached.as_ref().map_or_else(Vec::new, |r| {
                r.connectors.iter().map(|one| one.0.clone()).collect()
            }),
            orders: self.common.orders.clone(),
        };
        let ports = Arc::new(ports);
        let module = Arc::new(ConnectorModule::new(
            Arc::new(SystemClock),
            random.clone(),
            ports.clone(),
            &key,
        ));
        let named = ports.reached.iter().map(|one| one.connector.clone());
        let known = (
            module.clone(),
            Arc::new(named.collect::<Vec<_>>()),
            alerts.clone(),
        );
        let jobs = self
            .common
            .jobs(Module::Connectors, &database, &alerts, &random);
        let work = work(jobs, &known)?;
        let registering = register(module.clone(), ports, reached);
        self.common.beside(registering);
        let offer = Offer {
            database,
            module: Storage,
            service: "wallet.v1.ConnectorService",
            operations: connectors::OPERATIONS,
            door: move |host| connectors::DbDoor(module.clone(), host),
        };
        Box::pin(self.common.serve(offer, random, work)).await
    }
}
