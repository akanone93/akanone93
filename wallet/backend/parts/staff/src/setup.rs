// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use configuration::checks::Documents;
use configuration::pack::Pack;
use configuration::sign::{Cell, Changes, KeyList, Outcome, Pending, Proposal, Unreachable};
use configuration::{Compile, Configuration, QUERIES, Reader, Rulebook};
use kit_db::{Database, Digest, Limits, Program as Instance, check_queries};
use kit_ids::{CellId, Clock, Random, StaffChangeId, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::health::{self, Health, Probe};
use kit_program::run::{Program, StartFault, stop_signal};
use kit_program::server::{Served, serve};
use kit_program::tls::{CertificateSource, FolderSource};
use kit_record::Journal;
use kit_request::{Home, Part};
use kit_sandbox::{Network, Rules};
use kit_telemetry::Sink;
use proofs::{Env, Word as _};
use tokio::net::TcpListener;
use tokio_postgres::{Config, NoTls};

use crate::door::{Reading, Records, context};

const SERVICE: &str = "wallet.v1.ConfigService";
const KNOWN: &[&str] = &[
    "cell.id",
    "cell.environment",
    "cell.institution",
    "server.listen",
    "server.health",
    "server.shutdownGrace",
    "database.address",
    "database.name",
    "certificates.folder",
    "keys.folder",
    "pack.file",
];

pub(crate) struct Staff {
    home: Home,
    institution: String,
    listen: std::net::SocketAddr,
    health: std::net::SocketAddr,
    grace: Duration,
    database: std::net::SocketAddr,
    name: String,
    certificates: PathBuf,
    keys: PathBuf,
    pack: PathBuf,
    build: [u8; 32],
}

fn configured(settings: &Settings) -> Result<Staff, ConfigFault> {
    let invalid = ConfigFault::Invalid;
    let cell = CellId::parse(settings.text("cell.id")?);
    let env = match settings.text("cell.environment")? {
        "test" => Env::Test,
        "live" => Env::Live,
        _ => return Err(invalid("cell.environment", "`test` or `live`")),
    };
    Ok(Staff {
        home: Home {
            cell: cell.map_err(|_| invalid("cell.id", "the ID of a cell"))?,
            env,
            part: Part::Own("staff", kit_contract::Module::Configuration),
        },
        institution: settings.text("cell.institution")?.to_owned(),
        listen: settings.address("server.listen")?,
        health: settings.local_address("server.health")?,
        grace: settings.seconds("server.shutdownGrace", 30, 5..=300)?,
        // Another machine needs TLS to the database, which this program does not have yet.
        database: settings.local_address("database.address")?,
        name: settings.text("database.name")?.to_owned(),
        certificates: settings.path("certificates.folder")?,
        keys: settings.path("keys.folder")?,
        pack: settings.path("pack.file")?,
        build: [0; 32],
    })
}

fn hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// The lines `release-line <hex>`, `loosen-wait <seconds>` and `staff <signer> <key> <hex>`.
/// Anything else, and anything twice, is refused.
fn trust(folder: &Path, cell: Cell) -> Option<KeyList> {
    let text = std::fs::read_to_string(folder.join("trust")).ok()?;
    let (mut release_line, mut wait, mut keys) = (None, None, BTreeMap::new());
    for line in text.lines().filter(|line| !line.is_empty()) {
        let words: Vec<&str> = line.split(' ').collect();
        let doubled = match words.as_slice() {
            ["release-line", key] => release_line.replace(hex(key)?).is_some(),
            ["loosen-wait", seconds] => wait.replace(seconds.parse().ok()?).is_some(),
            ["staff", signer, id, key] => {
                let of = ((*signer).to_owned(), (*id).to_owned());
                keys.insert(of, hex(key)?).is_some()
            }
            _ => return None,
        };
        if doubled {
            return None;
        }
    }
    Some(KeyList {
        cell,
        keys,
        release_line: release_line?,
        loosen_wait: Duration::from_secs(wait?),
    })
}

/// No compiler of rules is linked: documents that need one are refused.
struct NoRules;

impl Compile for NoRules {
    fn compile(&self, documents: &Documents) -> Result<Rulebook, String> {
        let needed = documents
            .keys()
            .find(|(kind, _)| !matches!(kind.as_str(), "institution" | "brand"));
        match needed {
            Some((kind, name)) => Err(format!("{kind}/{name}")),
            None => Ok(Rulebook::new()),
        }
    }
}

/// The module `staff` is not reachable: no change is opened or counted as signed.
struct NoChanges;

impl Changes for NoChanges {
    fn prepare(&self, _: Proposal) -> Pending<'_, StaffChangeId> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
    fn outcome(&self, _: StaffChangeId) -> Pending<'_, Outcome> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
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

impl Staff {
    fn database(&self, random: &dyn Random) -> Result<Database, StartFault> {
        let mut config = Config::new();
        config
            .host(self.database.ip().to_string())
            .port(self.database.port())
            .user("staff")
            .dbname(&self.name);
        let mut instance = [0; 8];
        random.fill(&mut instance);
        let program = Instance {
            instance: format!("staff-{}", u64::from_be_bytes(instance)),
            build: Digest::new(self.build),
        };
        let limits = Limits {
            connections: 8,
            statement: Duration::from_secs(5),
            lock_wait: Duration::from_secs(2),
        };
        Database::open(config, NoTls, program, limits)
            .map_err(|_| StartFault::Database("the connection is refused"))
    }

    async fn module(
        &self,
        database: &Database,
        random: Arc<dyn Random>,
        trust: KeyList,
        pack: Pack,
    ) -> Result<(Configuration, Arc<Reader>), StartFault> {
        let unavailable = || StartFault::Database("not reachable");
        let mut ctx =
            context(database, random.as_ref(), "configuration").ok_or_else(unavailable)?;
        let queries: Vec<_> = QUERIES.iter().flat_map(|q| q.iter().copied()).collect();
        let found = check_queries(&mut ctx, &queries)
            .await
            .map_err(|_| unavailable())?;
        if !found.is_empty() {
            return Err(StartFault::Queries(found.join("; ")));
        }
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let started = Reader::start(
            &mut ctx,
            pack,
            Arc::new(NoRules),
            clock.clone(),
            Arc::new(trust),
        );
        let reader = Arc::new(
            started
                .await
                .map_err(|_| StartFault::Serve("no valid configuration is in force"))?,
        );
        let module = Configuration::new(reader.clone(), clock, random, Arc::new(NoChanges));
        Ok((module, reader))
    }
}

fn probes(database: Database, source: Arc<FolderSource>) -> Vec<(&'static str, Probe)> {
    let ready: Probe = Box::new(move || {
        let database = database.clone();
        Box::pin(async move {
            let Some(mut ctx) = context(&database, &SystemRandom, "configuration") else {
                return false;
            };
            let queries: Vec<_> = QUERIES.iter().take(1).flat_map(|q| q.iter()).collect();
            let first: Vec<_> = queries.into_iter().take(1).copied().collect();
            check_queries(&mut ctx, &first)
                .await
                .is_ok_and(|f| f.is_empty())
        })
    });
    let certificate: Probe = Box::new(move || {
        let held = source.own().is_some() && source.authority().is_some();
        Box::pin(async move { held })
    });
    vec![("database", ready), ("certificate", certificate)]
}

impl Program for Staff {
    fn configure() -> Result<Self, StartFault> {
        let path = std::env::args_os().nth(1).ok_or(ConfigFault::File)?;
        let settings = Settings::load(Path::new(&path), KNOWN)?;
        let mut staff = configured(&settings)?;
        let own = std::fs::read("/proc/self/exe").map_err(|_| StartFault::Keys("own build"))?;
        staff.build.copy_from_slice(digest(&SHA256, &own).as_ref());
        Ok(staff)
    }

    fn rules(&self) -> Rules {
        Rules {
            read: vec![
                self.certificates.clone(),
                self.keys.clone(),
                self.pack.clone(),
            ],
            network: Some(Network {
                listen: vec![self.listen.port(), self.health.port()],
                connect: vec![self.database.port()],
            }),
            bounds: None,
        }
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let cell = Cell {
            id: self.home.cell,
            institution: self.institution.clone(),
            environment: self.home.env.write(),
        };
        let trust = trust(&self.keys, cell).ok_or(StartFault::Keys("the list of trusted keys"))?;
        let pack = std::fs::read(&self.pack)
            .ok()
            .and_then(|bytes| Pack::read(&bytes).ok())
            .ok_or(StartFault::Keys("the country pack"))?;
        let source = Arc::new(FolderSource::new(self.certificates.clone()));
        if source.own().is_none() || source.authority().is_none() {
            return Err(StartFault::Keys("the certificate"));
        }
        let database = self.database(random.as_ref())?;
        let (module, reader) = self.module(&database, random.clone(), trust, pack).await?;
        let mut instance = [0; 16];
        random.fill(&mut instance);
        let journal = Journal::new("staff", instance, Digest::new(self.build))
            .ok_or(StartFault::Serve("the journal"))?;
        let bound = |_| StartFault::Serve("the address cannot be used");
        let listener = TcpListener::bind(self.listen).await.map_err(bound)?;
        let probe = TcpListener::bind(self.health).await.map_err(bound)?;
        let stopping = Arc::new(AtomicBool::new(false));
        let health = Arc::new(Health {
            dependencies: probes(database.clone(), source.clone()),
            stopping: stopping.clone(),
        });
        let served = Served {
            home: self.home,
            service: SERVICE,
            door: Reading {
                module,
                database: database.clone(),
                random: random.clone(),
            },
            audit: Records {
                journal,
                database: database.clone(),
                random: random.clone(),
            },
            source,
            time: Arc::new(SystemClock),
            random: random.clone(),
            sink: Arc::new(Lines),
        };
        let stop = async {
            stop_signal().await;
            stopping.store(true, Ordering::SeqCst);
        };
        let refresh = async {
            loop {
                tokio::time::sleep(configuration::POLL_INTERVAL).await;
                if let Some(mut ctx) = context(&database, random.as_ref(), "configuration") {
                    // A failure keeps the last snapshot, which goes stale by itself.
                    drop(reader.refresh(&mut ctx).await);
                }
            }
        };
        let cannot = |_| StartFault::Serve("TLS");
        tokio::select! {
            ended = serve(served, listener, stop, self.grace) => ended.map(drop).map_err(cannot),
            () = health::serve(health, probe) => Err(StartFault::Serve("health")),
            () = refresh => Ok(()),
        }
    }
}
