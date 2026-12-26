// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program. The snapshots of `configuration` do not reach it
//! yet: currency and country are settings of the program, and it does not start without them.

use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::Module;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{COMMON, Common, Offer, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;

/// The settings of this program alone.
const OWN: [&str; 2] = ["risk.currency", "risk.homeCountry"];

pub(crate) struct RiskProgram {
    common: Common,
    currency: String,
    country: String,
}

/// Every port that `risk` leaves to its default answers that it does not know.
struct Absent(Arc<risk::Settings>);

impl risk::Ports for Absent {
    fn settings(&self) -> Arc<risk::Settings> {
        self.0.clone()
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

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let keys =
            module_keys(&self.common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
        let database = self.common.database(random.as_ref())?;
        self.common
            .check(risk::Storage, &database, random.as_ref(), risk::QUERIES)
            .await?;
        let settings = risk::Settings::new(&self.currency, &self.country);
        let module = Arc::new(risk::RiskModule::new(
            Arc::new(SystemClock),
            random.clone(),
            Arc::new(Absent(Arc::new(settings))),
            &keys.mark,
        ));
        let offer = Offer {
            database,
            module: risk::Storage,
            service: "wallet.v1.RiskService",
            operations: risk::OPERATIONS,
            door: move |host| risk::DbDoor(module.clone(), host),
        };
        self.common
            .serve(offer, random, std::future::pending())
            .await
    }
}
