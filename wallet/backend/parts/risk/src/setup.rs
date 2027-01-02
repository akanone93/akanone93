// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program. Its currency is a setting of the program; the country
//! and every other value come from the release in force. Only a test cell may start it without
//! one, and then the file names the country.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_db::Database;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::ask::Asking;
use kit_program::config::{ConfigFault, Settings};
use kit_program::jobs::done;
use kit_program::part::{COMMON, Common, Offer, context, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;

use kit_money::Currency;
use standing::{Chosen, KEYS, Live, Place, Release, Standing};

use crate::bell::Bell;
use crate::chosen::{catalog, settings};
use crate::keys::Signers;
use crate::news::ToRisk;

/// The settings of this program alone.
const OWN: [&str; 2] = ["risk.currency", "risk.homeCountry"];

/// The time between two reads of the releases of rules (`RSK-032`: in use within 10 s).
const RELOAD: Duration = Duration::from_secs(4);

pub(crate) struct RiskProgram {
    common: Common,
    standing: Option<Standing>,
    currency: Currency,
    /// The country, only without a release.
    country: Option<String>,
}

/// What the release in force says about risk.
struct Told {
    settings: Arc<risk::Settings>,
    /// What a signed set of rules may name.
    catalog: risk::Catalog,
}

/// The ports of `risk`: a person is restricted through `parties` where the program knows its
/// address; every other port answers that it does not know.
struct Joined {
    told: Arc<Live<Told>>,
    parties: Option<Asking>,
    random: Arc<dyn Random>,
    signers: Signers,
    bell: Bell,
}

impl risk::Ports for Joined {
    fn settings(&self) -> Arc<risk::Settings> {
        self.told.now().settings.clone()
    }

    fn catalog(&self) -> risk::Catalog {
        self.told.now().catalog.clone()
    }

    fn signed(&self, staff: &str, digest: &[u8], signature: &[u8]) -> bool {
        self.signers.signed(staff, digest, signature)
    }

    fn events_behind(&self) {
        let _ = self.bell.raise("risk.eventsBehind");
    }

    fn rescreen_late(&self) {
        let _ = self.bell.raise("risk.rescreenLate");
    }

    fn signals_differ(&self, _: i64) {
        let _ = self.bell.raise("risk.signalsDiffer");
    }

    fn fraud_report_due(&self, _: &str, _: &str) {
        let _ = self.bell.raise("risk.fraudReportDue");
    }

    fn fraud_register_late(&self, _: &str) {
        let _ = self.bell.raise("risk.fraudRegisterLate");
    }

    fn report_taken_back<'a>(&'a self, _: &'a str) -> risk::Later<'a, bool> {
        Box::pin(core::future::ready(self.bell.raise("risk.reportTakenBack")))
    }

    fn decisions_differ(&self, _: &[String]) {
        let _ = self.bell.raise("risk.decisionsDiffer");
    }

    fn surge(&self, _: &[String]) {
        let _ = self.bell.raise("risk.surge");
    }

    fn restrict_party<'a>(&'a self, party: &'a str) -> risk::Later<'a, bool> {
        Box::pin(async move {
            let Some(parties) = &self.parties else {
                return false;
            };
            // Each attempt is one intention: a restriction that was lifted is set again.
            let mut once = [0; 16];
            self.random.fill(&mut once);
            let once = format!("{:032x}", u128::from_be_bytes(once));
            crate::asked::restrict(parties, party, &once).await
        })
    }
}

fn configured(settings: &Settings) -> Result<RiskProgram, StartFault> {
    let invalid = ConfigFault::Invalid("server", "the part of risk");
    let part = Part::home(Module::Risk).ok_or(invalid)?;
    let common = Common::read(settings, part, "risk")?;
    let standing = Standing::given(settings, &common)?;
    let currency = Currency::parse(settings.text("risk.currency")?);
    let country = match (&standing, settings.text("risk.homeCountry")) {
        (None, Ok(text)) if text.len() == 2 && text.bytes().all(|b| b.is_ascii_uppercase()) => {
            Some(text.to_owned())
        }
        (Some(_), Err(_)) => None,
        _ => {
            let form = "two capital letters, and only without a release";
            return Err(ConfigFault::Invalid("risk.homeCountry", form).into());
        }
    };
    Ok(RiskProgram {
        common,
        standing,
        currency: currency.map_err(|_| ConfigFault::Invalid("risk.currency", "a currency"))?,
        country,
    })
}

/// Reads the newest release. One that fails a check is not taken and the one before stays.
async fn reload(module: &risk::RiskModule, database: &Database, random: &dyn Random) {
    let Some(mut ctx) = context(database, random, "risk") else {
        return;
    };
    drop(module.reload(&mut ctx).await);
}

async fn follow(module: Arc<risk::RiskModule>, database: Database, random: Arc<dyn Random>) {
    loop {
        tokio::time::sleep(RELOAD).await;
        reload(&module, &database, random.as_ref()).await;
    }
}

impl RiskProgram {
    /// The values of the release in force, which this program then follows.
    async fn settings(&mut self, random: &Arc<dyn Random>) -> Result<Arc<Live<Told>>, StartFault> {
        let currency = self.currency;
        let Some(standing) = self.standing.take() else {
            let country = self.country.as_deref().unwrap_or_default();
            let settings = risk::Settings::new(currency.code(), country);
            return Ok(Arc::new(Live::fixed(Told {
                settings: Arc::new(settings),
                catalog: risk::Catalog::default(),
            })));
        };
        let alerts = self.common.alerts(Module::Risk, random)?;
        let standing = Arc::new(standing);
        let begun = standing.begin(&mut self.common, Module::Risk, &alerts);
        begun.await?;
        let register = include_str!("../../../../registers/settings/risk.json");
        let make = move |chosen: &Chosen, release: &Release| {
            let place = Place::of(release)?;
            Ok(Told {
                settings: Arc::new(settings(chosen, &place, currency)?),
                catalog: catalog(chosen, &place.country)?,
            })
        };
        Live::new(standing, register, alerts, make).map(Arc::new)
    }
}

impl Program for RiskProgram {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON.iter().copied().chain(OWN).chain(KEYS).collect();
        let settings = Settings::load(&path, &known)?;
        configured(&settings)
    }

    fn rules(&self) -> Rules {
        let files = self.standing.as_ref().map_or(&[][..], Standing::files);
        let mut rules = self.common.rules(files);
        if let Some(network) = rules.network.as_mut() {
            let followed = self.standing.iter().map(Standing::port);
            network.connect.extend(followed);
        }
        rules
    }

    async fn serve(mut self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let keys =
            module_keys(&self.common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
        let database = self.common.database(random.as_ref())?;
        self.common
            .check(risk::Storage, &database, random.as_ref(), risk::QUERIES)
            .await?;
        let told = self.settings(&random).await?;
        let alerts = self.common.alerts(Module::Risk, &random)?;
        self.common
            .delivers::<risk::RiskEvent>(&database, &alerts)?;
        let parties = match self.common.people {
            None => None,
            Some(address) => {
                let source = self.common.source()?;
                let time = Arc::new(SystemClock);
                let asking = Asking::new(Module::Risk, self.common.home, source, time);
                Some(asking.reaching(Module::Parties, address, "wallet.v1.PartyService"))
            }
        };
        let ports = Joined {
            told,
            parties,
            random: random.clone(),
            signers: Signers::read(&self.common.keys),
            bell: Bell::new(alerts.clone(), Arc::new(SystemClock)),
        };
        let module = Arc::new(risk::RiskModule::new(
            Arc::new(SystemClock),
            random.clone(),
            Arc::new(ports),
            &keys.mark,
        ));
        // Without a release that both signatures carry there is no decision.
        reload(&module, &database, random.as_ref()).await;
        let inbox = Arc::new(ToRisk(module.clone()));
        self.common.receives(Module::Risk, &database, inbox);
        self.common
            .beside(follow(module.clone(), database.clone(), random.clone()));
        let jobs = self.common.jobs(Module::Risk, &database, &alerts, &random);
        let work = kit_program::jobs!(jobs, module;
            keep_up => |ctx| done(Box::pin(module.keep_up(&mut ctx)).await);
        );
        let offer = Offer {
            database,
            module: risk::Storage,
            service: "wallet.v1.RiskService",
            operations: risk::OPERATIONS,
            door: move |host| risk::DbDoor(module.clone(), host),
        };
        Box::pin(self.common.serve(offer, random, work)).await
    }
}
