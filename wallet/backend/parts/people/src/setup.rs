// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::Module;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::jobs::done;
use kit_program::part::{COMMON, Common, Offer, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;
use parties::keys::LocalKeys;

use crate::absent::Absent;
use crate::keys::masters;

/// The settings of this program alone: where `consent` serves.
const OWN: [&str; 2] = ["consent.listen", "consent.health"];
/// Data keys of one kind that are opened in a minute, the lowest value of
/// `party.protectedRate`; the rates of an institution do not reach the program yet.
const OPENINGS: u32 = 60;

pub(crate) struct People {
    parties: Common,
    consent: Common,
}

fn serving(
    settings: &Settings,
    module: Module,
    user: &str,
    at: Option<(SocketAddr, SocketAddr)>,
) -> Result<Common, ConfigFault> {
    let invalid = ConfigFault::Invalid("server", "the part of people");
    let part = Part::home(module).ok_or(invalid)?;
    let mut common = Common::read(settings, part, user)?;
    if let Some((listen, health)) = at {
        (common.listen, common.health) = (listen, health);
    }
    Ok(common)
}

fn configured(settings: &Settings) -> Result<People, ConfigFault> {
    // Each module signs in as itself, so one user for both is refused.
    if settings.text("database.user").is_ok() {
        return Err(ConfigFault::Invalid("database.user", "no value"));
    }
    let at = (
        settings.address("consent.listen")?,
        settings.local_address("consent.health")?,
    );
    Ok(People {
        parties: serving(settings, Module::Parties, "people", None)?,
        consent: serving(settings, Module::Consent, "consent", Some(at))?,
    })
}

async fn parties(mut common: Common, random: Arc<dyn Random>) -> Result<(), StartFault> {
    let keys = module_keys(&common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
    let masters = masters(&common.keys).ok_or(StartFault::Keys("the master keys of persons"))?;
    let database = common.database(random.as_ref())?;
    common
        .check(
            parties::Storage,
            &database,
            random.as_ref(),
            parties::QUERIES,
        )
        .await?;
    let service = LocalKeys::new(
        masters,
        Arc::new(SystemClock),
        random.clone(),
        OPENINGS,
        OPENINGS,
    );
    let module = Arc::new(parties::Parties::new(
        Arc::new(SystemClock),
        random.clone(),
        Arc::new(service),
        &keys.mark,
        parties::Settings::default(),
        Arc::new(parties::EventOutbox),
    ));
    let alerts = common.alerts(Module::Parties, &random)?;
    common.delivers::<parties::PartyEvent>(&database, &alerts)?;
    let offer = Offer {
        database,
        module: parties::Storage,
        service: "wallet.v1.PartyService",
        operations: parties::OPERATIONS,
        door: move |host| parties::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, std::future::pending())).await
}

async fn consent(mut common: Common, random: Arc<dyn Random>) -> Result<(), StartFault> {
    let keys = module_keys(&common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
    let database = common.database(random.as_ref())?;
    common
        .check(
            consent::Storage,
            &database,
            random.as_ref(),
            consent::QUERIES,
        )
        .await?;
    let secrets = consent::Secrets::new(&keys.mark, &keys.seal)
        .ok_or(StartFault::Keys("the keys of the module"))?;
    let module = Arc::new(consent::ConsentModule::new(
        Arc::new(SystemClock),
        random.clone(),
        Arc::new(Absent),
        secrets,
    ));
    let alerts = common.alerts(Module::Consent, &random)?;
    common.delivers::<consent::ConsentEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Consent, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        sweep => |ctx| done(module.sweep(&mut ctx, &Absent).await);
    );
    let offer = Offer {
        database,
        module: consent::Storage,
        service: "wallet.v1.ConsentService",
        operations: consent::OPERATIONS,
        door: move |host| consent::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

impl Program for People {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON.iter().copied().chain(OWN).collect();
        let settings = Settings::load(&path, &known)?;
        Ok(configured(&settings)?)
    }

    fn rules(&self) -> Rules {
        let mut rules = self.parties.rules(&[]);
        if let Some(network) = rules.network.as_mut() {
            network
                .listen
                .extend([self.consent.listen.port(), self.consent.health.port()]);
        }
        rules
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        tokio::try_join!(
            Box::pin(parties(self.parties, random.clone())),
            Box::pin(consent(self.consent, random)),
        )?;
        Ok(())
    }
}
