// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::Module;
use kit_ids::{Random, SystemRandom};
use kit_money::Currency;
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{COMMON, Common, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;

/// The modules that this program can serve.
#[derive(Clone, Copy)]
enum Served {
    Messages,
    Operations,
    Reporting,
    Trust,
    Support,
    Reach,
    Insights,
}

pub(crate) struct Service {
    common: Common,
    served: Served,
    currency: Option<Currency>,
    /// Where `risk` listens, for `operations`.
    risk: Option<SocketAddr>,
}

fn configured(settings: &Settings) -> Result<Service, ConfigFault> {
    let (served, module, user) = match settings.text("module")? {
        "messages" => (Served::Messages, Module::Messages, "message"),
        "operations" => (Served::Operations, Module::Operations, "operations"),
        "reporting" => (Served::Reporting, Module::Reporting, "report"),
        "trust" => (Served::Trust, Module::Trust, "trust"),
        "support" => (Served::Support, Module::Support, "support"),
        "reach" => (Served::Reach, Module::Reach, "reach"),
        "insights" => (Served::Insights, Module::Insights, "insight"),
        _ => {
            let expected =
                "`messages`, `operations`, `reporting`, `trust`, `support`, `reach` or `insights`";
            return Err(ConfigFault::Invalid("module", expected));
        }
    };
    let invalid = ConfigFault::Invalid("module", "a module with a part");
    let part = Part::home(module).ok_or(invalid)?;
    // The snapshots of `configuration` do not reach the program yet, and `insights` does not
    // start without the currency of the institution.
    let currency = match served {
        Served::Insights => {
            let invalid = ConfigFault::Invalid("currency", "the code of a currency");
            let code = settings.text("currency")?;
            Some(Currency::parse(code).map_err(|_| invalid)?)
        }
        _ => None,
    };
    let risk = match served {
        Served::Operations if settings.text("risk.address").is_ok() => {
            Some(settings.address("risk.address")?)
        }
        _ => None,
    };
    Ok(Service {
        risk,
        currency,
        common: Common::read(settings, part, user)?,
        served,
    })
}

impl Program for Service {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON
            .iter()
            .copied()
            .chain(["module", "currency", "risk.address"])
            .collect();
        let settings = Settings::load(&path, &known)?;
        Ok(configured(&settings)?)
    }

    fn rules(&self) -> Rules {
        let mut rules = self.common.rules(&[]);
        if let (Some(network), Some(risk)) = (rules.network.as_mut(), self.risk) {
            network.connect.push(risk.port());
        }
        rules
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let keys =
            module_keys(&self.common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
        let database = self.common.database(random.as_ref())?;
        match self.served {
            Served::Messages => {
                Box::pin(crate::messaging::serve(self.common, database, keys, random)).await
            }
            Served::Operations => {
                Box::pin(crate::operating::serve(
                    self.common,
                    database,
                    &keys,
                    random,
                    self.risk,
                ))
                .await
            }
            Served::Reporting => {
                Box::pin(crate::reports::serve(self.common, database, &keys, random)).await
            }
            Served::Trust => {
                Box::pin(crate::joined::trust(self.common, database, &keys, random)).await
            }
            Served::Support => {
                Box::pin(crate::joined::support(self.common, database, &keys, random)).await
            }
            Served::Reach => Box::pin(crate::joined::reach(self.common, database, random)).await,
            Served::Insights => {
                let currency = self.currency.ok_or(ConfigFault::Missing("currency"))?;
                Box::pin(crate::joined::insights(
                    self.common,
                    database,
                    currency,
                    &keys,
                    random,
                ))
                .await
            }
        }
    }
}
