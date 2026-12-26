// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::Module;
use kit_ids::{Random, SystemRandom};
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
}

pub(crate) struct Service {
    common: Common,
    served: Served,
}

fn configured(settings: &Settings) -> Result<Service, ConfigFault> {
    let (served, module, user) = match settings.text("module")? {
        "messages" => (Served::Messages, Module::Messages, "message"),
        "operations" => (Served::Operations, Module::Operations, "operations"),
        "reporting" => (Served::Reporting, Module::Reporting, "report"),
        "trust" => (Served::Trust, Module::Trust, "trust"),
        "support" => (Served::Support, Module::Support, "support"),
        "reach" => (Served::Reach, Module::Reach, "reach"),
        _ => {
            let expected = "`messages`, `operations`, `reporting`, `trust`, `support` or `reach`";
            return Err(ConfigFault::Invalid("module", expected));
        }
    };
    let invalid = ConfigFault::Invalid("module", "a module with a part");
    let part = Part::home(module).ok_or(invalid)?;
    Ok(Service {
        common: Common::read(settings, part, user)?,
        served,
    })
}

impl Program for Service {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON.iter().copied().chain(["module"]).collect();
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
        }
    }
}
