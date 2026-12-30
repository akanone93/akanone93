// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::People;
use configuration::pack::Pack;
use configuration::sign::Cell;
use configuration::{POLL_INTERVAL, Reader};
use kit_contract::Module;
use kit_db::{Cause, Database};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{BusinessDate, BusinessZone, Clock, ClosingTime, Random, SystemClock, SystemRandom};
use kit_money::Currency;
use kit_program::ask::Asking;
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{COMMON, Common, Offer, context, hex};
use kit_program::run::{Program as Steps, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;
use ledger::Ledger;
use movement::{Engine, RESUME_AFTER, RESUME_PAUSE};
use pricing_limits::Code;
use proofs::Word as _;

use crate::compose::{Core, Outside, compose};
use crate::following::Follower;
use crate::keys::{Seal, trust};
use crate::rules::{Compiler, Current};
use crate::screening::Risk;
use crate::standing::{NoEnds, NoGuard, NoPin, Silent};

const OWN: [&str; 6] = [
    "cell.institution",
    "pack.file",
    "pack.base",
    "engine.currency",
    "risk.address",
    "configuration.address",
];

/// The settings of the program.
pub struct Program {
    common: Common,
    institution: String,
    pack: PathBuf,
    base: Option<PathBuf>,
    currency: Currency,
    risk: Option<SocketAddr>,
    configuration: SocketAddr,
}

fn signature(of: &Path) -> PathBuf {
    let mut name = of.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

fn configured(settings: &Settings) -> Result<Program, ConfigFault> {
    let invalid = ConfigFault::Invalid("server", "the part of the engine");
    let part = Part::home(Module::Movement).ok_or(invalid)?;
    let optional = |name: &'static str| settings.text(name).is_ok();
    let currency = Currency::parse(settings.text("engine.currency")?)
        .map_err(|_| ConfigFault::Invalid("engine.currency", "a currency"))?;
    Ok(Program {
        common: Common::read(settings, part, "engine")?,
        institution: settings.text("cell.institution")?.to_owned(),
        pack: settings.path("pack.file")?,
        base: optional("pack.base")
            .then(|| settings.path("pack.base"))
            .transpose()?,
        currency,
        risk: optional("risk.address")
            .then(|| settings.address("risk.address"))
            .transpose()?,
        configuration: settings.address("configuration.address")?,
    })
}

impl Program {
    fn cell(&self) -> Cell {
        Cell {
            id: self.common.home.cell,
            institution: self.institution.clone(),
            environment: self.common.home.env.write(),
        }
    }

    /// The country pack, only with the signature of the release line beside each file.
    fn pack(&self) -> Option<Pack> {
        let trust = trust(&self.common.keys, self.cell())?;
        let read = |file: &PathBuf| {
            let text = std::fs::read_to_string(signature(file)).ok()?;
            Some((std::fs::read(file).ok()?, hex(text.trim_end_matches('\n'))?))
        };
        let own = read(&self.pack)?;
        let base = match &self.base {
            Some(file) => Some(read(file)?),
            None => None,
        };
        let base = base.as_ref().map(|(b, s)| (b.as_slice(), s.as_slice()));
        Pack::load_signed((&own.0, &own.1), base, &trust).ok()
    }

    fn asking(
        &self,
        to: Module,
        address: SocketAddr,
        service: &'static str,
    ) -> Result<Asking, StartFault> {
        let source = self.common.source()?;
        let time = Arc::new(SystemClock);
        let asking = Asking::new(Module::Movement, self.common.home, source, time);
        Ok(asking.reaching(to, address, service))
    }

    /// The engine over the newest snapshot, with what reaches this program.
    fn engine(
        &self,
        database: &Database,
        random: &Arc<dyn Random>,
        reader: &Arc<Reader>,
        pack: &Pack,
    ) -> Result<(Engine, Ledger), StartFault> {
        let keys = &self.common.keys;
        let chain = Seal::read(&keys.join("chain")).ok_or(StartFault::Keys("the chain key"))?;
        // Nothing is instructed to the guard yet; a program without the key does not start.
        Seal::read(&keys.join("instruction")).ok_or(StartFault::Keys("the instruction key"))?;
        let risk = match self.risk {
            None => None,
            Some(address) => Some(self.asking(Module::Risk, address, "wallet.v1.RiskService")?),
        };
        let people = match self.common.people {
            None => None,
            Some(address) => {
                Some(self.asking(Module::Parties, address, "wallet.v1.PartyService")?)
            }
        };
        let unreadable = || StartFault::Keys("the country pack");
        let zone = pack
            .on("calendar.timeZone", &today(&SystemClock))
            .and_then(|found| match &found.value {
                configuration::values::Setting::Code(name) => BusinessZone::parse(name).ok(),
                _ => None,
            })
            .ok_or_else(unreadable)?;
        let core = Core {
            cell: self.common.home.cell,
            country: Code::parse(&pack.country).map_err(|_| unreadable())?,
            currency: self.currency,
            zone,
            closing: ClosingTime::parse("00:00").map_err(|_| unreadable())?,
        };
        let outside = Outside {
            configuration: Arc::new(Current(reader.clone())),
            people: Arc::new(People::new(people, Arc::new(SystemClock))),
            screening: Arc::new(Risk(risk)),
            ends: Arc::new(NoEnds),
            pins: Arc::new(NoPin),
            guard: Arc::new(NoGuard),
            stops: Arc::new(Silent),
            chain_key: Arc::new(chain),
        };
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        Ok(compose(
            core,
            database.clone(),
            clock,
            random.clone(),
            outside,
        ))
    }
}

fn today(clock: &dyn Clock) -> String {
    clock.now().to_string().chars().take(10).collect()
}

/// Keeps the snapshot, the business day and the unfinished movements up to date.
async fn work(
    asking: Follower,
    reader: Arc<Reader>,
    (engine, ledger): (Engine, Ledger),
    (database, random): (Database, Arc<dyn Random>),
) {
    let follows = async {
        loop {
            if !asking.follow(&reader).await {
                tokio::time::sleep(POLL_INTERVAL).await;
            }
        }
    };
    let carries = async {
        let boundaries = Boundaries::default();
        loop {
            tokio::time::sleep(RESUME_PAUSE).await;
            let Some(mut ctx) = context(&database, random.as_ref(), "engine") else {
                continue;
            };
            boundaries.step_boundary(Boundary::new(
                "engine.TurnDay",
                "turn",
                Moment::BeforeChange,
            ));
            if let Ok(due) = BusinessDate::parse(&today(&SystemClock)) {
                while ctx
                    .transaction(Cause::operation("ledger.TurnDay"), async |tx| {
                        ledger.turn_day(tx, due).await
                    })
                    .await
                    .is_ok_and(|turned| turned.is_some())
                {}
            }
            let after = i64::try_from(RESUME_AFTER.as_millis()).unwrap_or(0);
            let before = SystemClock.now().unix_millis().saturating_sub(after);
            // A movement that fails stays for the next run.
            drop(engine.resume(&mut ctx, before, 100).await);
        }
    };
    tokio::join!(follows, carries);
}

impl Steps for Program {
    fn configure() -> Result<Self, StartFault> {
        let path = std::env::args_os().nth(1).ok_or(ConfigFault::File)?;
        let known: Vec<&'static str> = COMMON.iter().chain(&OWN).copied().collect();
        let settings = Settings::load(Path::new(&path), &known)?;
        Ok(configured(&settings)?)
    }

    fn rules(&self) -> Rules {
        let files = std::iter::once(&self.pack).chain(&self.base);
        let files: Vec<PathBuf> = files
            .flat_map(|file| [file.clone(), signature(file)])
            .collect();
        let mut rules = self.common.rules(&files);
        if let Some(network) = rules.network.as_mut() {
            let ports = self.risk.iter().chain([&self.configuration]);
            network.connect.extend(ports.map(SocketAddr::port));
        }
        rules
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let pack = self.pack().ok_or(StartFault::Keys("the country pack"))?;
        let list = trust(&self.common.keys, self.cell())
            .ok_or(StartFault::Keys("the list of trusted keys"))?;
        let database = self.common.database(random.as_ref())?;
        let queries: Vec<_> = [
            ledger::QUERIES,
            wallets::QUERIES,
            pricing_limits::QUERIES,
            movement::QUERIES,
        ]
        .concat();
        self.common
            .check(movement::Storage, &database, random.as_ref(), &queries)
            .await?;
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let compiler = Compiler {
            pack: pack.clone(),
            clock: clock.clone(),
            currency: self.currency,
        };
        let reader = Arc::new(Reader::empty(
            pack.clone(),
            Arc::new(compiler),
            clock,
            Arc::new(list),
        ));
        let built = self.engine(&database, &random, &reader, &pack)?;
        let source = self.common.source()?;
        let asking = Follower::new(self.common.home, source, self.configuration)
            .ok_or(StartFault::Serve("no part serves the configuration"))?;
        // Not ready, and nothing served, before the newest snapshot is held.
        while !reader.ready() {
            if !asking.follow(&reader).await {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
        let engine = Arc::new(built.0.clone());
        let offer = Offer {
            database: database.clone(),
            module: movement::Storage,
            service: "wallet.v1.MovementService",
            operations: movement::OPERATIONS,
            door: move |host| movement::DbDoor(engine.clone(), host),
        };
        let beside = work(asking, reader, built, (database, random.clone()));
        Box::pin(self.common.serve(offer, random, beside)).await
    }
}
