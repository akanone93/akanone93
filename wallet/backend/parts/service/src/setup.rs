// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::Module;
use kit_db::Database;
use kit_ids::{Random, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{COMMON, Common, ModuleKeys, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;
use standing::{OWN, Own, Standing};

use crate::around::Around;
use crate::net::{Net, Reach};

/// The modules of this program, with their names and sign-ins at the database.
const SERVED: &[(&str, Module, &str)] = &[
    ("accounts", Module::Accounts, "accounts"),
    ("agents", Module::Agents, "agents"),
    ("business", Module::Business, "business"),
    ("cards", Module::Cards, "cards"),
    ("lending", Module::Lending, "lending"),
    ("marketplace", Module::Marketplace, "market"),
    ("merchants", Module::Merchants, "merchants"),
    ("onboarding", Module::Onboarding, "onboarding"),
    ("payments", Module::Payments, "payments"),
    ("savings", Module::Savings, "savings"),
    ("transfers", Module::Transfers, "transfers"),
    ("messages", Module::Messages, "message"),
    ("operations", Module::Operations, "operations"),
    ("reporting", Module::Reporting, "report"),
    ("trust", Module::Trust, "trust"),
    ("support", Module::Support, "support"),
    ("reach", Module::Reach, "reach"),
    ("insights", Module::Insights, "insight"),
    ("migration", Module::Migration, "migration"),
];

/// The setting that names the folder of the text packs.
const TEXTS: &str = "texts.folder";

pub(crate) struct Service {
    common: Common,
    module: Module,
    /// What the module knows of the other parts and of the institution.
    reach: Reach,
    own: Own,
    /// The release in force; nothing for `operations` in a test cell whose file names no server
    /// of it, where the delivered values count.
    standing: Option<Standing>,
    /// Where `risk` listens, for `operations`.
    risk: Option<SocketAddr>,
    /// The folder of the text packs, for `messages`.
    texts: Option<PathBuf>,
}

fn configured(settings: &Settings) -> Result<Service, StartFault> {
    let named = settings.text("module")?;
    let mut all = SERVED.iter();
    let (_, module, user) = all
        .find(|(name, ..)| *name == named)
        .ok_or(ConfigFault::Invalid("module", "a module of this program"))?;
    let part = Part::home(*module);
    let part = part.ok_or(ConfigFault::Invalid("module", "a module with a part"))?;
    let risk = match module {
        Module::Operations if settings.text("risk.address").is_ok() => {
            Some(settings.address("risk.address")?)
        }
        _ => None,
    };
    let common = Common::read(settings, part, user)?;
    Ok(Service {
        module: *module,
        reach: match module {
            Module::Operations => Reach::default(),
            _ => Reach::read(settings, *module)?,
        },
        own: Own::read(settings)?,
        standing: match module {
            Module::Operations => Standing::given(settings, &common)?,
            _ => Some(Standing::read(settings, &common)?),
        },
        risk,
        common,
        texts: match (module, settings.text(TEXTS)) {
            (Module::Messages, Ok(_)) => Some(settings.path(TEXTS)?),
            (_, Ok(_)) => {
                return Err(ConfigFault::Invalid(TEXTS, "only for the module messages").into());
            }
            _ => None,
        },
    })
}

/// Serves a module of [`SERVED`].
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
        Module::Onboarding => {
            Box::pin(crate::onboarding::serve(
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
        Module::Trust => {
            Box::pin(crate::joined::trust(common, database, around, keys, random)).await
        }
        Module::Support => {
            Box::pin(crate::joined::support(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Reach => Box::pin(crate::joined::reach(common, database, around, random)).await,
        Module::Insights => {
            Box::pin(crate::joined::insights(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Migration => {
            Box::pin(crate::moving::serve(common, database, around, keys, random)).await
        }
        Module::Reporting => {
            Box::pin(crate::reports::serve(
                common, database, around, keys, random,
            ))
            .await
        }
        Module::Messages => {
            Box::pin(crate::messaging::serve(
                common,
                database,
                around,
                keys.clone(),
                random,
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
            .chain(["module", TEXTS])
            .chain(OWN.iter().copied())
            .chain(standing::KEYS)
            .chain(crate::net::known())
            .collect();
        let settings = Settings::load(&path, &known)?;
        configured(&settings)
    }

    fn rules(&self) -> Rules {
        let files = self.standing.as_ref().map_or(&[][..], Standing::files);
        let texts = self.texts.iter().cloned();
        let files: Vec<PathBuf> = files.iter().cloned().chain(texts).collect();
        let mut rules = self.common.rules(&files);
        if let Some(network) = rules.network.as_mut() {
            let risk = self.risk.iter().map(SocketAddr::port);
            network.connect.extend(risk.chain(self.reach.ports()));
            let configuration = self.standing.iter().map(Standing::port);
            network.connect.extend(configuration);
        }
        rules
    }

    async fn serve(mut self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let keys =
            module_keys(&self.common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
        let database = self.common.database(random.as_ref())?;
        if let Some(relay) = crate::net::relay(&self.common, self.module, &self.reach)? {
            self.common.relays(relay);
        }
        let net = Net::new(&self.common, self.module, self.reach, random.clone())?;
        let alerts = self.common.alerts(self.module, &random)?;
        let Some(standing) = self.standing else {
            let (common, around) = (self.common, (None, self.risk));
            let work = crate::operating::serve(common, database, &keys, random, around);
            return Box::pin(work).await;
        };
        let standing = Arc::new(standing);
        let begun = standing.begin(&mut self.common, self.module, &alerts);
        begun.await?;
        let around = Around {
            net,
            own: self.own,
            standing,
            alerts,
            texts: self.texts,
        };
        if self.module == Module::Operations {
            let around = (Some(around), self.risk);
            let work = crate::operating::serve(self.common, database, &keys, random, around);
            return Box::pin(work).await;
        }
        Box::pin(join(
            self.module,
            self.common,
            database,
            around,
            &keys,
            random,
        ))
        .await
    }
}
