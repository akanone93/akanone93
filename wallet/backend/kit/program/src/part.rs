// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every program that serves a module over the network does alike: the settings that all
//! of them have, the database, the health, the stop.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Door, Module, Operation};
use kit_db::{
    Checked, Config, Context, Database, Deadline, Digest, Limits, NoTls, Owner, Principal,
    Program as Instance, Request, Trace, check_queries,
};
use kit_flow::Boundaries;
use kit_ids::{CellId, Random, SystemClock};
use kit_record::Journal;
use kit_request::{Home, ListKeys, Part, Setup};
use kit_sandbox::{Network, Rules};
use kit_telemetry::Sink;
use proofs::{Algorithm, Env, Key, Keys, Session, StaffSession, Word as _};
use tokio::net::TcpListener;

use crate::applied::compare;
use crate::client::Target;
use crate::config::{ConfigFault, Settings};
use crate::ground::{Asked, Ground, PerCall, Persons};
use crate::health::{self, Health, Probe};
use crate::lists::{Copies, keep_lists};
use crate::rights::{PARTY_SERVICE, PartyRights};
use crate::run::{StartFault, stop_signal};
use crate::server::{Served, serve};
use crate::tls::{CertificateSource, FolderSource};

/// The settings that every such program knows.
pub const COMMON: [&str; 12] = [
    "cell.id",
    "cell.environment",
    "server.listen",
    "server.health",
    "server.shutdownGrace",
    "database.address",
    "database.name",
    "certificates.folder",
    "keys.folder",
    "database.user",
    "copies.folder",
    "people.address",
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
    database: SocketAddr,
    name: String,
    user: String,
    /// The folder of its certificate.
    pub certificates: PathBuf,
    /// The folder of its keys.
    pub keys: PathBuf,
    /// Where the lists of the owners arrive; without it no call for a person passes.
    pub copies: Option<PathBuf>,
    /// Where the part `people` listens; without it no call of a person who acts for somebody
    /// else passes.
    pub people: Option<SocketAddr>,
    build: [u8; 32],
}

/// A context for work of the program itself.
#[must_use]
pub fn context(database: &Database, random: &dyn Random, principal: &str) -> Option<Context> {
    let mut trace = [0; 16];
    random.fill(&mut trace);
    let request = Request {
        trace: Trace::new(trace),
        hash: Digest::new([0; 32]),
        principal: Principal::parse(principal).ok()?,
    };
    let deadline = Deadline::after(Duration::from_secs(10));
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
        Ok(Self {
            home: Home {
                cell: cell.map_err(|_| invalid("cell.id", "the ID of a cell"))?,
                env,
                part,
            },
            listen: settings.address("server.listen")?,
            health: settings.local_address("server.health")?,
            grace: settings.seconds("server.shutdownGrace", 30, 5..=300)?,
            // Another machine needs TLS to the database, which this program does not have yet.
            database: settings.local_address("database.address")?,
            name: settings.text("database.name")?.to_owned(),
            user: user.to_owned(),
            certificates: settings.path("certificates.folder")?,
            keys: settings.path("keys.folder")?,
            copies: settings.path("copies.folder").ok(),
            people: match settings.text("people.address") {
                Ok(_) => Some(settings.address("people.address")?),
                Err(_) => None,
            },
            build,
        })
    }

    /// What such a program keeps: its certificate, its keys, these files and its ports.
    #[must_use]
    pub fn rules(&self, files: &[PathBuf]) -> Rules {
        let mut read = vec![self.certificates.clone(), self.keys.clone()];
        read.extend_from_slice(files);
        read.extend(self.copies.clone());
        Rules {
            read,
            network: Some(Network {
                listen: vec![self.listen.port(), self.health.port()],
                connect: core::iter::once(self.database.port())
                    .chain(self.people.map(|people| people.port()))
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

    /// What checks passes: the file `tokens` in the folder of keys, with lines
    /// `identity <name> <hex of the public key>` and `staff <name> <hex>`; the lists may tell
    /// the keys instead. Without the file and without lists every call for a person is refused.
    ///
    /// # Errors
    /// For a file that cannot be read completely.
    pub fn persons(&self) -> Result<Option<Persons>, StartFault> {
        let text = std::fs::read_to_string(self.keys.join("tokens")).ok();
        if text.is_none() && self.copies.is_none() {
            return Ok(None);
        }
        let setup = Setup {
            identity_issuer: self.issuer(Module::Identity)?,
            staff_issuer: self.issuer(Module::Staff)?,
            tolerance: Duration::from_secs(1),
            home: self.home,
        };
        let text = text.unwrap_or_default();
        let lines = text.lines().filter(|line| !line.is_empty());
        let keys: Option<Vec<Key>> = lines.map(|line| self.token_key(&setup, line)).collect();
        let keys = keys.and_then(|keys| Keys::new(keys).ok());
        let keys = keys.ok_or(StartFault::Keys("the keys of tokens"))?;
        let rights = None;
        Ok(Some(Persons {
            setup,
            keys,
            rights,
        }))
    }

    /// The job of the lists: the folder of the settings and the keys of the file `lists` in the
    /// folder of keys, with lines `identity <hex>` and `staff <hex>`.
    ///
    /// # Errors
    /// For a folder without a file that can be read completely.
    pub fn lists(&self) -> Result<Option<Copies>, StartFault> {
        let Some(folder) = self.copies.clone() else {
            return Ok(None);
        };
        let unread = StartFault::Keys("the keys of lists");
        let Ok(text) = std::fs::read_to_string(self.keys.join("lists")) else {
            return Err(unread);
        };
        let mut keys = ListKeys::default();
        for line in text.lines().filter(|line| !line.is_empty()) {
            let (owner, public) = line.split_once(' ').unwrap_or((line, ""));
            let public = hex(public).filter(|public| public.len() == 65);
            match (owner, public) {
                ("identity", Some(public)) => keys.identity = Some(public),
                ("staff", Some(public)) => keys.staff = Some(public),
                _ => return Err(unread),
            }
        }
        Ok(Some(Copies { folder, keys }))
    }

    /// What checks passes, with `party.CheckRight` of the part `people` for who acts for
    /// somebody else, where its address is set.
    fn persons_with_rights(
        &self,
        source: Arc<FolderSource>,
    ) -> Result<Option<Persons>, StartFault> {
        let mut persons = self.persons()?;
        let part = Part::home(Module::Parties);
        if let (Some(persons), Some(address), Some(part)) = (persons.as_mut(), self.people, part) {
            persons.rights = Some(Arc::new(PartyRights {
                home: self.home,
                people: Target {
                    part,
                    address,
                    service: PARTY_SERVICE,
                    boundaries: Boundaries::default(),
                },
                source,
                time: Arc::new(SystemClock),
            }));
        }
        Ok(persons)
    }

    fn issuer(&self, module: Module) -> Result<String, StartFault> {
        let part = Part::home(module).ok_or(StartFault::Keys("the keys of tokens"))?;
        Ok(self.home.identity(part))
    }

    fn token_key(&self, setup: &Setup, line: &str) -> Option<Key> {
        let words: Vec<&str> = line.split(' ').collect();
        let [signer, name, public] = words.as_slice() else {
            return None;
        };
        let cell = proofs::CellId::read(&self.home.cell.to_string()).ok()?;
        let name = proofs::Text::read(name).ok()?;
        let public = hex(public)?;
        let (algorithm, env) = (Algorithm::Es256, self.home.env);
        let key = |issuer: &str| proofs::Text::read(issuer).ok();
        match *signer {
            "identity" => {
                let issuer = key(&setup.identity_issuer)?;
                Key::new::<Session>(name, algorithm, issuer, cell, env, &public).ok()
            }
            "staff" => {
                let issuer = key(&setup.staff_issuer)?;
                Key::new::<StaffSession>(name, algorithm, issuer, cell, env, &public).ok()
            }
            _ => None,
        }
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
        let found = check_queries(&mut ctx, queries)
            .await
            .map_err(|_| unavailable())?;
        if !found.is_empty() {
            return Err(StartFault::Queries(found.join("; ")));
        }
        Ok(())
    }

    fn probes(database: Database, source: Arc<FolderSource>) -> Vec<(&'static str, Probe)> {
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
        let certificate: Probe = Box::new(move || {
            let held = source.own().is_some() && source.authority().is_some();
            Box::pin(async move { held })
        });
        vec![("database", ready), ("certificate", certificate)]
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
        let copies = self.lists()?;
        let source = self.source()?;
        let persons = self.persons_with_rights(source.clone())?;
        let journal = self.journal(random.as_ref())?;
        let bound = |_| StartFault::Serve("the address cannot be used");
        let listener = TcpListener::bind(self.listen).await.map_err(bound)?;
        let probe = TcpListener::bind(self.health).await.map_err(bound)?;
        let stopping = Arc::new(AtomicBool::new(false));
        let health = Arc::new(Health {
            dependencies: Self::probes(offer.database.clone(), source.clone()),
            stopping: stopping.clone(),
        });
        let ground = Arc::new(Ground {
            module: offer.module,
            database: offer.database,
            journal,
            boundaries: Boundaries::default(),
            persons,
        });
        let (made, audit) = (offer.door, ground.clone());
        let (home, kept, fill) = (self.home, ground.clone(), random.clone());
        let lists = async move {
            match copies {
                Some(copies) => keep_lists(kept, home, copies, fill).await,
                None => std::future::pending().await,
            }
        };
        let served = Served {
            home: self.home,
            service: offer.service,
            operations: offer.operations,
            door: move |asked: Asked| {
                made(PerCall {
                    ground: ground.clone(),
                    asked,
                })
            },
            audit,
            source,
            time: Arc::new(SystemClock),
            random,
            sink: Arc::new(Lines),
        };
        let stop = async {
            stop_signal().await;
            stopping.store(true, Ordering::SeqCst);
        };
        let cannot = |_| StartFault::Serve("TLS");
        tokio::select! {
            ended = serve(served, listener, stop, self.grace) => ended.map(drop).map_err(cannot),
            () = health::serve(health, probe) => Err(StartFault::Serve("health")),
            () = work => Err(StartFault::Serve("the work of the module has ended")),
            () = lists => Err(StartFault::Serve("the job of the lists has ended")),
        }
    }
}
