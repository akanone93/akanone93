// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::Module;
use kit_db::Database;
use kit_ids::{Random, SystemRandom};
use kit_money::Currency;
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{COMMON, Common, ModuleKeys, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;

use crate::around::{Alerts, Around};
use crate::chosen::{HOUSE, House};
use crate::net::{Net, Reach};

/// The modules that this program can serve.
enum Served {
    Messages,
    Operations,
    Reporting,
    Trust,
    Support,
    Reach,
    Insights,
    /// A module that asks others, with all that it was told about them.
    Joined(Module, Box<Known>),
}

/// The modules that ask others, with their names and sign-ins at the database.
const JOINED: &[(&str, Module, &str)] = &[
    ("accounts", Module::Accounts, "accounts"),
    ("agents", Module::Agents, "agents"),
    ("business", Module::Business, "business"),
    ("cards", Module::Cards, "cards"),
    ("lending", Module::Lending, "lending"),
    ("marketplace", Module::Marketplace, "market"),
    ("merchants", Module::Merchants, "merchants"),
    ("payments", Module::Payments, "payments"),
    ("savings", Module::Savings, "savings"),
    ("transfers", Module::Transfers, "transfers"),
];

/// What such a module knows of the other parts and of the institution.
struct Known {
    reach: Reach,
    house: House,
}

pub(crate) struct Service {
    common: Common,
    served: Served,
    currency: Option<Currency>,
    /// Where `risk` listens, for `operations`.
    risk: Option<SocketAddr>,
}

fn joined(settings: &Settings) -> Result<Option<Service>, ConfigFault> {
    let named = settings.text("module")?;
    let Some((_, module, user)) = JOINED.iter().find(|(name, ..)| *name == named) else {
        return Ok(None);
    };
    let around = Known {
        reach: Reach::read(settings, *module)?,
        house: House::read(settings)?,
    };
    let part = Part::home(*module);
    let part = part.ok_or(ConfigFault::Invalid("module", "a module with a part"))?;
    Ok(Some(Service {
        common: Common::read(settings, part, user)?,
        served: Served::Joined(*module, Box::new(around)),
        currency: None,
        risk: None,
    }))
}

fn configured(settings: &Settings) -> Result<Service, ConfigFault> {
    if let Some(service) = joined(settings)? {
        return Ok(service);
    }
    let (served, module, user) = match settings.text("module")? {
        "messages" => (Served::Messages, Module::Messages, "message"),
        "operations" => (Served::Operations, Module::Operations, "operations"),
        "reporting" => (Served::Reporting, Module::Reporting, "report"),
        "trust" => (Served::Trust, Module::Trust, "trust"),
        "support" => (Served::Support, Module::Support, "support"),
        "reach" => (Served::Reach, Module::Reach, "reach"),
        "insights" => (Served::Insights, Module::Insights, "insight"),
        _ => {
            return Err(ConfigFault::Invalid("module", "a module of this program"));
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

/// Serves a module of [`JOINED`].
async fn join(
    module: Module,
    common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    match module {
        Module::Accounts => {
            Box::pin(crate::accounts::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Agents => {
            Box::pin(crate::agents::serve(common, database, around, keys, random)).await
        }
        Module::Business => {
            Box::pin(crate::business::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Cards => {
            Box::pin(crate::cards::serve(common, database, around, keys, random)).await
        }
        Module::Lending => {
            Box::pin(crate::lending::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Marketplace => {
            Box::pin(crate::marketplace::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Merchants => {
            Box::pin(crate::merchants::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Payments => {
            Box::pin(crate::payments::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Savings => {
            Box::pin(crate::savings::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Transfers => {
            Box::pin(crate::transfers::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        _ => Err(ConfigFault::Invalid("module", "a module of this program").into()),
    }
}

impl Program for Service {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON
            .iter()
            .copied()
            .chain(["module"])
            .chain(HOUSE.iter().copied())
            .chain(crate::net::known())
            .collect();
        let settings = Settings::load(&path, &known)?;
        Ok(configured(&settings)?)
    }

    fn rules(&self) -> Rules {
        let mut rules = self.common.rules(&[]);
        if let (Some(network), Some(risk)) = (rules.network.as_mut(), self.risk) {
            network.connect.push(risk.port());
        }
        if let (Some(network), Served::Joined(_, around)) = (rules.network.as_mut(), &self.served) {
            network.connect.extend(around.reach.ports());
        }
        rules
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let keys =
            module_keys(&self.common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
        let database = self.common.database(random.as_ref())?;
        match self.served {
            Served::Joined(module, known) => {
                let net = Net::new(&self.common, module, known.reach, random.clone())?;
                let alerts = Alerts::new(module, known.house.institution, random.clone());
                let around = Around {
                    net,
                    house: known.house,
                    alerts,
                };
                Box::pin(join(module, self.common, database, around, &keys, random)).await
            }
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
