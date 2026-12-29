// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program. The snapshots of `configuration` do not reach it
//! yet: currency and country are settings of the program, and it does not start without them.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_db::Database;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::ask::Asking;
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{COMMON, Common, Offer, context, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;

use crate::keys::Signers;
use crate::news::ToRisk;

/// The settings of this program alone.
const OWN: [&str; 2] = ["risk.currency", "risk.homeCountry"];

/// The time between two reads of the releases of rules (`RSK-032`: in use within 10 s).
const RELOAD: Duration = Duration::from_secs(4);

pub(crate) struct RiskProgram {
    common: Common,
    currency: String,
    country: String,
}

/// The ports of `risk`: a person is restricted through `parties` where the program knows its
/// address; every other port answers that it does not know.
struct Joined {
    settings: Arc<risk::Settings>,
    parties: Option<Asking>,
    random: Arc<dyn Random>,
    signers: Signers,
}

impl risk::Ports for Joined {
    fn settings(&self) -> Arc<risk::Settings> {
        self.settings.clone()
    }

    fn signed(&self, staff: &str, digest: &[u8], signature: &[u8]) -> bool {
        self.signers.signed(staff, digest, signature)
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

fn capitals(settings: &Settings, name: &'static str, length: usize) -> Result<String, ConfigFault> {
    let text = settings.text(name)?;
    if text.len() == length && text.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Ok(text.to_owned());
    }
    Err(ConfigFault::Invalid(name, "a code in capital letters"))
}

fn configured(settings: &Settings) -> Result<RiskProgram, ConfigFault> {
    let invalid = ConfigFault::Invalid("server", "the part of risk");
    let part = Part::home(Module::Risk).ok_or(invalid)?;
    Ok(RiskProgram {
        common: Common::read(settings, part, "risk")?,
        currency: capitals(settings, "risk.currency", 3)?,
        country: capitals(settings, "risk.homeCountry", 2)?,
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

impl Program for RiskProgram {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON.iter().copied().chain(OWN).collect();
        let settings = Settings::load(&path, &known)?;
        Ok(configured(&settings)?)
    }

    fn rules(&self) -> Rules {
        self.common.rules(&[])
    }

    async fn serve(mut self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let keys =
            module_keys(&self.common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
        let database = self.common.database(random.as_ref())?;
        self.common
            .check(risk::Storage, &database, random.as_ref(), risk::QUERIES)
            .await?;
        let settings = risk::Settings::new(&self.currency, &self.country);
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
            settings: Arc::new(settings),
            parties,
            random: random.clone(),
            signers: Signers::read(&self.common.keys),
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
        let rules = follow(module.clone(), database.clone(), random.clone());
        let offer = Offer {
            database,
            module: risk::Storage,
            service: "wallet.v1.RiskService",
            operations: risk::OPERATIONS,
            door: move |host| risk::DbDoor(module.clone(), host),
        };
        Box::pin(self.common.serve(offer, random, rules)).await
    }
}
