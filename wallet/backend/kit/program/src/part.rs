// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every program that serves a module over the network does alike: the settings that all
//! of them have, the database, the health, the stop.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Door, Module, Operation};
use kit_db::{
    Cause, Checked, Config, Context, Database, Deadline, Digest, Limits, NoTls, Owner, Principal,
    Program as Instance, Request, Trace, check_queries,
};
use kit_events::Published;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{CellId, InstitutionId, Random, SystemClock};
use kit_record::{Journal, Record, Signal};
use kit_request::{Home, ListOwner, Part};
use kit_sandbox::{Network, Rules};
use kit_telemetry::Sink;
use proofs::Env;
use tokio::net::TcpListener;

use crate::alerts::Alerts;
use crate::applied::{compare, copied};
use crate::approved::{Approvals, Marked};
use crate::config::{ConfigFault, Settings};
use crate::ground::{Asked, Ground, Held, PerCall};
use crate::health::{self, Health, Probe};
use crate::inside::{Inside, Opened, way};
use crate::jobs::Jobs;
use crate::lists::{Source, keep_if};
use crate::news::{Courier, Inbox, Intake, deliver};
use crate::orders::{Current, Orders, Reader};
use crate::relay::Relay;
use crate::run::{StartFault, stop_signal};
use crate::server::{Served, serve_beside};
use crate::staffed::StaffRights;
use crate::tls::{CertificateSource, FolderSource};
use kit_wire::sound::{LOOK, Sound, Unsound};

/// The settings that every such program knows.
pub const COMMON: [&str; 17] = [
    "cell.id",
    "cell.environment",
    "server.listen",
    "server.health",
    "server.shutdownGrace",
    "server.clockTolerance",
    "database.address",
    "database.name",
    "certificates.folder",
    "keys.folder",
    "database.user",
    "identity.address",
    "staff.address",
    "people.address",
    "watch.address",
    "events.receivers",
    "institution",
];
/// Connections to the database of one program.
const CONNECTIONS: usize = 8;

/// The settings of one serving program.
pub struct Common {
    /// Cell, environment and program.
    pub home: Home,
    /// Where it serves.
    pub listen: SocketAddr,
    /// Where it tells its health.
    pub health: SocketAddr,
    /// How long running calls get at a stop.
    pub grace: Duration,
    /// How far its clock may differ.
    pub(crate) tolerance: Duration,
    database: SocketAddr,
    name: String,
    user: String,
    /// The folder of its certificate.
    pub certificates: PathBuf,
    /// The folder of its keys.
    pub keys: PathBuf,
    /// Where the programs of the owners of lists listen; without a list no call for a person
    /// passes.
    pub owners: Vec<(ListOwner, SocketAddr)>,
    /// Where the part `people` listens; without it no call of a person who acts for somebody
    /// else passes.
    pub people: Option<SocketAddr>,
    /// The rights and places of staff, from the own copy of the lists.
    pub staff: Arc<StaffRights>,
    /// The stop orders of the watch, which every program asks and obeys.
    pub orders: Arc<Orders>,
    /// Where the watch serves them; without it nothing is ever known of them.
    watch: Option<SocketAddr>,
    build: [u8; 32],
    /// How the content of each operation with a mark of this program is made; a program says
    /// it before it serves. An operation that is not named here gets no approval.
    pub marked: Vec<Marked>,
    /// The institution, which every line of the log names.
    pub institution: Option<InstitutionId>,
    /// Where the receivers of its events listen, as `risk 127.0.0.1:9001, movement …` says.
    pub receivers: Vec<(Module, SocketAddr)>,
    intake: Option<Intake>,
    /// The receivers of events that run in this same program, with the way to each (W-0036).
    within: Vec<(Module, Inside)>,
    /// Where the other modules of this program call this one; nothing if none does.
    pub inside: Option<Opened>,
    current: Option<Current>,
    relay: Option<Arc<Relay>>,
    beside: Vec<Pin<Box<dyn Future<Output = ()> + Send>>>,
}

/// The addresses of the receivers of events. Two for one module are a mistake.
fn receivers(settings: &Settings) -> Result<Vec<(Module, SocketAddr)>, ConfigFault> {
    let name = "events.receivers";
    let Ok(text) = settings.text(name) else {
        return Ok(Vec::new());
    };
    let mut all: Vec<(Module, SocketAddr)> = Vec::new();
    for entry in text.split(',') {
        let one = entry.trim().split_once(' ').and_then(|(module, at)| {
            let module = Module::ALL.iter().find(|known| known.name() == module)?;
            Some((*module, at.trim().parse().ok()?))
        });
        let one = one.filter(|(module, _)| all.iter().all(|(known, _)| known != module));
        all.push(one.ok_or(ConfigFault::Invalid(
            name,
            "each module once with its address",
        ))?);
    }
    Ok(all)
}

/// The owners whose address is set.
fn owners(settings: &Settings) -> Result<Vec<(ListOwner, SocketAddr)>, ConfigFault> {
    let names = [
        (ListOwner::Identity, "identity.address"),
        (ListOwner::Staff, "staff.address"),
    ];
    let set = names
        .into_iter()
        .filter(|(_, name)| settings.text(name).is_ok());
    set.map(|(owner, name)| Ok((owner, settings.address(name)?)))
        .collect()
}

/// The longest check of the queries before a program serves. One answer of the database is
/// bounded by itself.
const CHECKING: Duration = Duration::from_mins(2);

/// A context for work of the program itself.
#[must_use]
pub fn context(database: &Database, random: &dyn Random, principal: &str) -> Option<Context> {
    context_for(database, random, principal, Duration::from_secs(10))
}

/// [`context`] for work that may take this long.
#[must_use]
pub fn context_for(
    database: &Database,
    random: &dyn Random,
    principal: &str,
    time: Duration,
) -> Option<Context> {
    let mut trace = [0; 16];
    random.fill(&mut trace);
    let request = Request {
        trace: Trace::new(trace),
        hash: Digest::new([0; 32]),
        principal: Principal::parse(principal).ok()?,
    };
    let deadline = Deadline::after(time);
    Some(Context::new(database, deadline, request))
}

/// Bytes from their hexadecimal text; nothing for any other text.
#[must_use]
pub fn hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// The two keys of a module: the file `module` in the folder of keys, with the lines
/// `mark <64 hex>` and `seal <64 hex>`.
#[derive(Clone)]
pub struct ModuleKeys {
    /// Marks and hashes contents.
    pub mark: [u8; 32],
    /// Seals what is kept.
    pub seal: [u8; 32],
}

/// The keys in this folder; nothing for a file of any other form.
#[must_use]
pub fn module_keys(folder: &std::path::Path) -> Option<ModuleKeys> {
    let text = std::fs::read_to_string(folder.join("module")).ok()?;
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let [mark, seal] = lines.as_slice() else {
        return None;
    };
    let key = |line: &str, name: &str| {
        let value = line.strip_prefix(name)?.strip_prefix(' ')?;
        <[u8; 32]>::try_from(hex(value)?).ok()
    };
    Some(ModuleKeys {
        mark: key(mark, "mark")?,
        seal: key(seal, "seal")?,
    })
}

/// Traces go to the standard error output, which the machine collects.
struct Lines;

impl Sink for Lines {
    fn offer(&self, line: String) {
        let mut out = std::io::stderr().lock();
        drop(std::io::Write::write_fmt(
            &mut out,
            format_args!("{line}\n"),
        ));
    }
}

/// What a program serves.
pub struct Offer<M, F> {
    /// The connections of its sign-in.
    pub database: Database,
    /// The storage of the module.
    pub module: M,
    /// The full name of the service, such as `wallet.v1.ConfigService`.
    pub service: &'static str,
    /// The declarations.
    pub operations: &'static [Operation],
    /// Makes the door of one call.
    pub door: F,
}

/// Where a program writes its lines.
#[must_use]
pub fn lines() -> Arc<dyn Sink> {
    Arc::new(Lines)
}

/// Writes that the clock of this machine has jumped; whether it is written.
async fn signalled<M: Owner>(ground: &Ground<M>, random: &dyn Random) -> bool {
    let Some(mut ctx) = context(&ground.database, random, "program") else {
        return false;
    };
    let records = [Record::signal(Signal::ClockDifference)];
    let cause = Cause::operation("kit.Alert");
    let boundary = Boundary::new("program.Clock", "clock alarm", Moment::BeforeChange);
    ground.boundaries.step_boundary(boundary);
    let written = ground
        .journal
        .write_alone(&mut ctx, ground.module, cause, &records);
    written.await.is_ok()
}

impl Common {
    /// Reads the settings of [`COMMON`]; `user` holds without `database.user`.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn read(settings: &Settings, part: Part, user: &str) -> Result<Self, ConfigFault> {
        let invalid = ConfigFault::Invalid;
        let cell = CellId::parse(settings.text("cell.id")?);
        let env = match settings.text("cell.environment")? {
            "test" => Env::Test,
            "live" => Env::Live,
            _ => return Err(invalid("cell.environment", "`test` or `live`")),
        };
        let user = settings.text("database.user").unwrap_or(user);
        let own = std::fs::read("/proc/self/exe").map_err(|_| invalid("server", "own build"))?;
        let mut build = [0; 32];
        build.copy_from_slice(digest(&SHA256, &own).as_ref());
        let home = Home {
            cell: cell.map_err(|_| invalid("cell.id", "the ID of a cell"))?,
            env,
            part,
        };
        let watch = match settings.text("watch.address") {
            Ok(_) => Some(settings.address("watch.address")?),
            Err(_) => None,
        };
        Ok(Self {
            home,
            staff: Arc::new(StaffRights::new(home, &settings.path("keys.folder")?)),
            orders: Arc::new(Orders::new(home, &settings.path("keys.folder")?)),
            watch,
            listen: settings.address("server.listen")?,
            health: settings.local_address("server.health")?,
            grace: settings.seconds("server.shutdownGrace", 30, 5..=300)?,
            tolerance: settings.clock_tolerance()?,
            // Another machine needs TLS to the database, which this program does not have yet.
            database: settings.local_address("database.address")?,
            name: settings.text("database.name")?.to_owned(),
            user: user.to_owned(),
            certificates: settings.path("certificates.folder")?,
            keys: settings.path("keys.folder")?,
            owners: owners(settings)?,
            people: match settings.text("people.address") {
                Ok(_) => Some(settings.address("people.address")?),
                Err(_) => None,
            },
            build,
            marked: Vec::new(),
            institution: match settings.text("institution") {
                Ok(text) => Some(
                    InstitutionId::parse(text)
                        .map_err(|_| invalid("institution", "the ID of an institution"))?,
                ),
                Err(_) => None,
            },
            receivers: receivers(settings)?,
            intake: None,
            within: Vec::new(),
            inside: None,
            current: None,
            relay: None,
            beside: Vec::new(),
        })
    }

    /// What such a program keeps: its certificate, its keys, these files and its ports.
    #[must_use]
    pub fn rules(&self, files: &[PathBuf]) -> Rules {
        let mut read = vec![self.certificates.clone(), self.keys.clone()];
        read.extend_from_slice(files);
        Rules {
            read,
            network: Some(Network {
                listen: vec![self.listen.port(), self.health.port()],
                connect: core::iter::once(self.database.port())
                    .chain(self.people.map(|people| people.port()))
                    .chain(self.watch.map(|watch| watch.port()))
                    .chain(self.owners.iter().map(|(_, owner)| owner.port()))
                    .chain(self.receivers.iter().map(|(_, at)| at.port()))
                    .collect(),
            }),
            bounds: None,
        }
    }

    /// The certificate of the program.
    ///
    /// # Errors
    /// Without a certificate that can be read.
    pub fn source(&self) -> Result<Arc<FolderSource>, StartFault> {
        let source = Arc::new(FolderSource::new(self.certificates.clone()));
        if source.own().is_none() || source.authority().is_none() {
            return Err(StartFault::Keys("the certificate"));
        }
        Ok(source)
    }

    /// The connections of the sign-in of this program.
    ///
    /// # Errors
    /// If they cannot be made.
    pub fn database(&self, random: &dyn Random) -> Result<Database, StartFault> {
        let mut config = Config::new();
        config
            .host(self.database.ip().to_string())
            .port(self.database.port())
            .user(&self.user)
            .dbname(&self.name);
        let mut instance = [0; 8];
        random.fill(&mut instance);
        let program = Instance {
            instance: format!("{}-{}", self.user, u64::from_be_bytes(instance)),
            build: Digest::new(self.build),
        };
        let limits = Limits {
            connections: CONNECTIONS,
            statement: Duration::from_secs(5),
            lock_wait: Duration::from_secs(2),
        };
        Database::open(config, NoTls, program, limits)
            .map_err(|_| StartFault::Database("the connection is refused"))
    }

    /// The pen of this instance.
    ///
    /// # Errors
    /// For a program that writes no records.
    pub fn journal(&self, random: &dyn Random) -> Result<Journal, StartFault> {
        let mut instance = [0; 16];
        random.fill(&mut instance);
        let name = match self.home.part {
            Part::Own(name, _) | Part::Shared(name) => name,
            Part::Edge(_) => "",
        };
        Journal::new(name, instance, Digest::new(self.build))
            .ok_or(StartFault::Serve("the journal"))
    }

    /// Compares the applied migrations with those of this program, then checks the queries of
    /// the module against the database.
    ///
    /// # Errors
    /// What does not fit.
    pub async fn check<M: Owner>(
        &self,
        storage: M,
        database: &Database,
        random: &dyn Random,
        queries: &[Checked],
    ) -> Result<(), StartFault> {
        let unavailable = || StartFault::Database("not reachable");
        let module = match self.home.part {
            Part::Own(_, module) => module.name(),
            Part::Shared(_) | Part::Edge(_) => "",
        };
        let mut ctx = context(database, random, "program").ok_or_else(unavailable)?;
        let differ = compare(&mut ctx, storage, module)
            .await
            .map_err(|_| unavailable())?;
        if !differ.is_empty() {
            return Err(StartFault::Migrations(differ.join("; ")));
        }
        if self.home.env == Env::Live {
            let held = copied(&mut ctx, storage).await;
            if !held.map_err(|_| unavailable())? {
                return Err(StartFault::Database("a change would count without a copy"));
            }
        }
        // Four at a time: over a bad network each question takes long (F-19).
        let (front, back) = queries.split_at(queries.len() / 2);
        let (first, second) = front.split_at(front.len() / 2);
        let (third, fourth) = back.split_at(back.len() / 2);
        let look = |queries| {
            Box::pin(async move {
                let ctx = context_for(database, random, "program", CHECKING);
                let mut ctx = ctx.ok_or_else(unavailable)?;
                let found = check_queries(&mut ctx, queries).await;
                found.map_err(|_| unavailable())
            })
        };
        let found = tokio::try_join!(look(first), look(second), look(third), look(fourth))?;
        let found = [found.0, found.1, found.2, found.3].concat();
        if !found.is_empty() {
            return Err(StartFault::Queries(found.join("; ")));
        }
        Ok(())
    }

    /// Reads the stop orders while the program serves.
    fn follow<M: Owner>(
        &self,
        ground: &Arc<Ground<M>>,
        source: Arc<FolderSource>,
    ) -> impl Future<Output = ()> + use<M> {
        let reader = Reader {
            orders: self.orders.clone(),
            module: std::marker::PhantomData::<M>,
            database: ground.database.clone(),
            home: self.home,
            source,
            watch: self.watch,
            boundaries: ground.boundaries.clone(),
        };
        reader.follow()
    }

    /// Looks at the clock and the certificate of this program for as long as it serves.
    fn look<M: Owner>(
        &self,
        sound: Arc<Sound>,
        ground: &Arc<Ground<M>>,
        random: Arc<dyn Random>,
    ) -> impl Future<Output = ()> + use<M> {
        let module = self.home.part.homed().next();
        let alerts = module.and_then(|module| self.alerts(module, &random).ok());
        let ground = ground.clone();
        let alert = move |about| {
            if let Some(alerts) = &alerts {
                alerts.raise(about);
            }
        };
        async move {
            let mut unwritten = false;
            loop {
                for found in sound.look() {
                    match found {
                        Unsound::Clock => {
                            alert("server.clockDifference");
                            unwritten = true;
                        }
                        Unsound::Certificate => alert("server.certificateNotRenewed"),
                    }
                }
                unwritten = unwritten && !signalled(&ground, random.as_ref()).await;
                tokio::time::sleep(LOOK).await;
            }
        }
    }

    fn probes<M: Owner>(
        &self,
        module: M,
        database: Database,
        sound: Arc<Sound>,
    ) -> Vec<(&'static str, Probe)> {
        let asked = database.clone();
        let copies: Probe = Box::new(move || {
            let database = asked.clone();
            Box::pin(async move {
                let random = kit_ids::SystemRandom;
                let Some(mut ctx) = context(&database, &random, "program") else {
                    return false;
                };
                copied(&mut ctx, module).await.unwrap_or(false)
            })
        });
        let ready: Probe = Box::new(move || {
            let database = database.clone();
            Box::pin(async move {
                let random = kit_ids::SystemRandom;
                let Some(mut ctx) = context(&database, &random, "program") else {
                    return false;
                };
                check_queries(&mut ctx, &[]).await.is_ok()
                    && ctx
                        .read(async |_| Ok::<_, kit_db::DbError>(()))
                        .await
                        .is_ok()
            })
        });
        let papers = sound.clone();
        let certificate: Probe = Box::new(move || {
            let held = papers.certified();
            Box::pin(async move { held })
        });
        let clock: Probe = Box::new(move || {
            let steady = sound.steady();
            Box::pin(async move { steady })
        });
        let mut probes = vec![
            ("database", ready),
            ("certificate", certificate),
            ("clock", clock),
        ];
        if self.home.env == Env::Live {
            probes.push(("copies", copies));
        }
        if let Some(current) = self.current.clone() {
            let newest: Probe = Box::new(move || {
                let held = current();
                Box::pin(async move { held })
            });
            probes.push(("configuration", newest));
        }
        probes
    }

    /// The alerts of a module of this program.
    ///
    /// # Errors
    /// Without the setting `institution`.
    pub fn alerts(&self, module: Module, random: &Arc<dyn Random>) -> Result<Alerts, StartFault> {
        let institution = self
            .institution
            .ok_or(ConfigFault::Missing("institution"))?;
        Ok(Alerts::new(module, institution, random.clone(), lines()))
    }

    /// The jobs of a module of this program, with none of them yet.
    #[must_use]
    pub fn jobs(
        &self,
        module: Module,
        database: &Database,
        alerts: &Alerts,
        random: &Arc<dyn Random>,
    ) -> Jobs {
        let (alerts, orders) = (alerts.clone(), self.orders.clone());
        Jobs::new(module, database.clone(), orders, alerts, random.clone())
    }

    /// Takes events for this module while it serves (`ARC-106`).
    pub fn receives(&mut self, module: Module, database: &Database, inbox: Arc<dyn Inbox>) {
        self.intake = Some(Intake::new(module, database.clone(), inbox));
    }

    /// Events for this module go by this way, because it runs in the same program: no program
    /// takes a connection from itself. To be said before [`Common::delivers`].
    pub fn hands(&mut self, module: Module, way: Inside) {
        self.within.push((module, way));
    }

    /// Hands the calls of persons for the modules behind this one on (module map §4).
    pub fn relays(&mut self, relay: Relay) {
        self.relay = Some(Arc::new(relay));
    }

    /// Runs this beside the server for as long as it serves.
    pub fn beside(&mut self, work: impl Future<Output = ()> + Send + 'static) {
        self.beside.push(Box::pin(work));
    }

    /// Ready, changing and at work only while `current` says yes (`CFG-012`).
    pub fn while_current(&mut self, current: Current) {
        self.orders.while_current(current.clone());
        self.current = Some(current);
    }

    /// Delivers the events of a module while it serves. Those for a receiver whose address is
    /// not set wait, and staff is alerted.
    ///
    /// # Errors
    /// Without a certificate that can be read.
    pub fn delivers<E: Published + 'static>(
        &mut self,
        database: &Database,
        alerts: &Alerts,
    ) -> Result<(), StartFault> {
        let source = self.source()?;
        let mut couriers = Vec::new();
        for entry in E::SUBSCRIPTIONS {
            let named = |module: &Module| module.name() == entry.subscriber;
            let within = self.within.iter().find(|(module, _)| named(module));
            let nowhere = SocketAddr::from(([127, 0, 0, 1], 0));
            let to = match within {
                Some((module, _)) => Some((*module, nowhere)),
                None => self.receivers.iter().find(|(m, _)| named(m)).copied(),
            };
            let way = within.map(|(_, way)| way.clone());
            let courier = to.and_then(|to| {
                let clock = Arc::new(SystemClock);
                Courier::new(source.clone(), self.home, to, (way, clock))
            });
            match courier {
                Some(courier) => couriers.push((entry.subscriber, courier)),
                None => alerts.raise("events.noReceiver"),
            }
        }
        let settings = kit_events::Settings::default();
        let work = deliver::<E>(
            database.clone(),
            self.home,
            settings,
            couriers,
            alerts.clone(),
        );
        self.beside.push(Box::pin(work));
        Ok(())
    }

    /// Serves until the signal to stop. `work` runs beside it and ends only with a fault.
    ///
    /// # Errors
    /// What keeps the program from serving.
    pub async fn serve<M, D, F>(
        self,
        offer: Offer<M, F>,
        random: Arc<dyn Random>,
        work: impl Future<Output = ()>,
    ) -> Result<(), StartFault>
    where
        M: Owner,
        D: Door + 'static,
        F: Fn(PerCall<M>) -> D + Send + Sync + 'static,
    {
        self.serving(offer, &[], random, work, Vec::new()).await
    }

    /// [`Common::serve`] for a module that also has these interfaces, which many modules have.
    /// Its door knows their operations by the full name
    /// ([`Beside`](kit_contract::Beside)).
    ///
    /// # Errors
    /// What keeps the program from serving.
    pub async fn serve_sharing<M, D, F>(
        self,
        offer: Offer<M, F>,
        shared: &'static [&'static [Operation]],
        random: Arc<dyn Random>,
        work: impl Future<Output = ()>,
    ) -> Result<(), StartFault>
    where
        M: Owner,
        D: Door + 'static,
        F: Fn(PerCall<M>) -> D + Send + Sync + 'static,
    {
        self.serving(offer, shared, random, work, Vec::new()).await
    }

    /// [`Common::serve`] for the program of an owner of lists, which gives its own lists to
    /// itself as `local`.
    ///
    /// # Errors
    /// What keeps the program from serving.
    pub async fn serve_owner<M, D, F>(
        self,
        offer: Offer<M, F>,
        random: Arc<dyn Random>,
        work: impl Future<Output = ()>,
        local: Vec<Source>,
    ) -> Result<(), StartFault>
    where
        M: Owner,
        D: Door + 'static,
        F: Fn(PerCall<M>) -> D + Send + Sync + 'static,
    {
        self.serving(offer, &[], random, work, local).await
    }

    async fn serving<M, D, F>(
        mut self,
        offer: Offer<M, F>,
        shared: &'static [&'static [Operation]],
        random: Arc<dyn Random>,
        work: impl Future<Output = ()>,
        local: Vec<Source>,
    ) -> Result<(), StartFault>
    where
        M: Owner,
        D: Door + 'static,
        F: Fn(PerCall<M>) -> D + Send + Sync + 'static,
    {
        let purposes = self.purposes()?;
        let source = self.source()?;
        let copies = self.lists(&source, local)?;
        let staff = self.staff.clone();
        let giver = copies.as_ref().and_then(|copies| {
            let mut sources = copies.sources.iter();
            let found = sources.find(|one| one.owner == ListOwner::Staff);
            found.map(|one| one.giver.clone())
        });
        let mut persons = self.persons_with_rights(source.clone(), copies.is_some())?;
        if let Some(persons) = persons.as_mut() {
            persons.approvals = Approvals::of(self.home, &self.owners, &self.marked, &source);
        }
        let journal = self.journal(random.as_ref())?;
        let bound = |_| StartFault::Serve("the address cannot be used");
        let listener = TcpListener::bind(self.listen).await.map_err(bound)?;
        let probe = TcpListener::bind(self.health).await.map_err(bound)?;
        let stopping = Arc::new(AtomicBool::new(false));
        let clock = Arc::new(SystemClock);
        let sound = Arc::new(Sound::new(clock, source.clone(), self.tolerance));
        let health = Arc::new(Health {
            dependencies: self.probes(offer.module, offer.database.clone(), sound.clone()),
            stopping: stopping.clone(),
        });
        let ground = Arc::new(Ground {
            module: offer.module,
            database: offer.database,
            journal,
            boundaries: Boundaries::default(),
            persons,
            orders: Some(Held {
                orders: self.orders.clone(),
                home: self.home,
                staff: staff.clone(),
            }),
        });
        let (database, boundaries) = (ground.database.clone(), ground.boundaries.clone());
        let rights = async move {
            match giver {
                Some(giver) => staff.follow::<M>(database, boundaries, giver).await,
                None => std::future::pending().await,
            }
        };
        let follow = self.follow(&ground, source.clone());
        let looks = self.look(sound, &ground, random.clone());
        let lists = keep_if(ground.clone(), self.home, copies, random.clone());
        let served = Served {
            home: self.home,
            service: offer.service,
            operations: offer.operations,
            shared,
            audit: ground.clone(),
            door: move |asked: Asked| {
                (offer.door)(PerCall {
                    ground: ground.clone(),
                    asked,
                })
            },
            source,
            time: Arc::new(SystemClock),
            random,
            sink: Arc::new(Lines),
            purposes,
            intake: self.intake.take().map(Arc::new),
            relay: self.relay.take(),
        };
        let mut beside = tokio::task::JoinSet::new();
        for work in self.beside.drain(..) {
            beside.spawn(work);
        }
        let beside = async {
            // Nothing beside the server is no end.
            if beside.join_next().await.is_none() {
                std::future::pending::<()>().await;
            }
        };
        let stop = async {
            stop_signal().await;
            stopping.store(true, Ordering::SeqCst);
        };
        let opened = self.inside.take().unwrap_or_else(|| way().1);
        let served = serve_beside(served, listener, opened, stop, self.grace);
        tokio::select! {
            ended = served => ended.map(drop).map_err(|_| StartFault::Serve("TLS")),
            () = health::serve(health, probe) => Err(StartFault::Serve("health")),
            () = work => Err(StartFault::Serve("the work of the module has ended")),
            () = beside => Err(StartFault::Serve("the delivery of events has ended")),
            () = rights => Err(StartFault::Serve("the job of the rights of staff has ended")),
            () = lists => Err(StartFault::Serve("the job of the lists has ended")),
            () = looks => Err(StartFault::Serve("the look at the own clock has ended")),
            () = follow => Err(StartFault::Serve("the reader of stop orders has ended")),
        }
    }
}
