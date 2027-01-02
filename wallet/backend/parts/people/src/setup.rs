// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::Module;
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::alerts::Alerts;
use kit_program::ask::Asking;
use kit_program::config::{ConfigFault, Settings};
use kit_program::inside::{Inside, way};
use kit_program::jobs::done;
use kit_program::part::{COMMON, Common, Offer, module_keys};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;
use parties::keys::LocalKeys;

use standing::{Chosen, KEYS, Live, Place, Release, Standing};

use crate::absent::Absent;
use crate::ages::{Ages, Knowing};
use crate::chosen::{Known, PARTIES, SIGN_IN, openings, persons};
use crate::keys::masters;
use crate::news::{ToConsent, ToParties};

/// The settings of this program alone: where `consent` serves.
const OWN: [&str; 2] = ["consent.listen", "consent.health"];
/// Data keys of one kind that are opened in a minute until a release says more.
const OPENINGS: u32 = 60;

pub(crate) struct People {
    parties: Served,
    consent: Served,
}

/// One of the two modules, with the release that it follows.
struct Served {
    common: Common,
    standing: Option<Standing>,
}

impl Served {
    fn read(settings: &Settings, common: Common) -> Result<Self, StartFault> {
        let standing = Standing::given(settings, &common)?;
        Ok(Self { common, standing })
    }

    /// Follows the release and makes the values of the module of it.
    async fn live<T>(
        &mut self,
        module: Module,
        (alerts, register): (&Alerts, &'static str),
        without: impl FnOnce() -> T,
        make: impl Fn(&Chosen, &Place, &Release) -> Result<T, StartFault> + Send + Sync + 'static,
    ) -> Result<Arc<Live<T>>, StartFault> {
        let Some(standing) = self.standing.take() else {
            return Ok(Arc::new(Live::fixed(without())));
        };
        let standing = Arc::new(standing);
        standing.begin(&mut self.common, module, alerts).await?;
        let make =
            move |chosen: &Chosen, release: &Release| make(chosen, &Place::of(release)?, release);
        Live::new(standing, register, alerts.clone(), make).map(Arc::new)
    }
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

fn configured(settings: &Settings) -> Result<People, StartFault> {
    // Each module signs in as itself, so one user for both is refused.
    if settings.text("database.user").is_ok() {
        return Err(ConfigFault::Invalid("database.user", "no value").into());
    }
    let at = (
        settings.address("consent.listen")?,
        settings.local_address("consent.health")?,
    );
    Ok(People {
        parties: Served::read(
            settings,
            serving(settings, Module::Parties, "people", None)?,
        )?,
        consent: Served::read(
            settings,
            serving(settings, Module::Consent, "consent", Some(at))?,
        )?,
    })
}

async fn parties(mut served: Served, random: Arc<dyn Random>) -> Result<(), StartFault> {
    let common = &mut served.common;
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
    let alerts = common.alerts(Module::Parties, &random)?;
    let service = Arc::new(LocalKeys::new(
        masters,
        Arc::new(SystemClock),
        random.clone(),
        OPENINGS,
        OPENINGS,
    ));
    let institution = common
        .institution
        .map(|institution| institution.to_string());
    let counted = service.clone();
    let made = {
        let random = random.clone();
        move |settings| {
            parties::Parties::new(
                Arc::new(SystemClock),
                random.clone(),
                service.clone(),
                &keys.mark,
                settings,
                Arc::new(parties::EventOutbox),
            )
        }
    };
    let first = made.clone();
    let without = move || first(parties::Settings::default());
    let told_of = move |chosen: &Chosen, place: &Place, release: &Release| {
        let institution = institution.as_deref();
        let institution = institution.ok_or(ConfigFault::Missing("institution"))?;
        let settings = persons(
            chosen,
            &Chosen::released(SIGN_IN, release)?,
            place,
            institution,
        )?;
        let (contact, protected) = openings(chosen)?;
        counted.set_rates(contact, protected);
        Ok(made(settings))
    };
    let told = (&alerts, PARTIES);
    let module = served.live(Module::Parties, told, without, told_of).await?;
    let mut common = served.common;
    common.delivers::<parties::PartyEvent>(&database, &alerts)?;
    let inbox = Arc::new(ToParties(module.clone()));
    common.receives(Module::Parties, &database, inbox);
    let jobs = common.jobs(Module::Parties, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        upkeep => |ctx| done(Box::pin(module.now().upkeep(&mut ctx)).await);
        drop_erased_keys => |ctx| done(module.now().drop_erased_keys(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: parties::Storage,
        service: "wallet.v1.PartyService",
        operations: parties::OPERATIONS,
        door: move |host| parties::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

/// The job of `consent`: who has come of age, how long data is kept, the terms of the release,
/// and what has passed.
async fn tend(
    ctx: &mut Context,
    module: &consent::ConsentModule,
    absent: &Absent,
    ages: &Ages,
) -> Result<(), GeneralError> {
    ages.wards(ctx, module, &absent.found).await?;
    if let Some(rules) = absent.kept() {
        module.keep(ctx, &rules).await?;
    }
    module.tend(ctx, &absent.accepted(), absent).await
}

async fn consent(
    mut served: Served,
    persons: Inside,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    let common = &mut served.common;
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
    let alerts = common.alerts(Module::Consent, &random)?;
    let register = include_str!("../../../../registers/settings/consent.json");
    let make =
        |chosen: &Chosen, place: &Place, release: &Release| Ok(Known::of(chosen, place, release)?);
    let told = (&alerts, register);
    let known = served.live(Module::Consent, told, Known::nothing, make);
    let known = known.await?;
    let absent = Absent::to(known.clone());
    let mut common = served.common;
    let module = Arc::new(consent::ConsentModule::new(
        Arc::new(SystemClock),
        random.clone(),
        Arc::new(absent.clone()),
        secrets,
    ));
    let (source, time) = (common.source()?, Arc::new(SystemClock));
    let asking = Asking::new(Module::Consent, common.home, source, time);
    common.hands(Module::Parties, persons.clone());
    let asking = asking.beside(Module::Parties, persons, "wallet.v1.PartyService");
    let round = std::sync::Mutex::default();
    let ages = Arc::new(Ages {
        asking,
        known,
        round,
    });
    common.delivers::<consent::ConsentEvent>(&database, &alerts)?;
    let inbox = Arc::new(ToConsent(module.clone()));
    common.receives(Module::Consent, &database, inbox);
    let swept = Arc::new((module.clone(), absent.clone(), ages.clone()));
    let jobs = common.jobs(Module::Consent, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, swept;
        sweep => |ctx| done(Box::pin(tend(&mut ctx, &swept.0, &swept.1, &swept.2)).await);
    );
    let offer = Offer {
        database,
        module: consent::Storage,
        service: "wallet.v1.ConsentService",
        operations: consent::OPERATIONS,
        door: move |host| {
            let ports = absent.for_one_call();
            let found = ports.found.clone();
            let own = Arc::new(module.with_ports(Arc::new(ports)));
            Knowing {
                door: consent::DbDoor(own, host),
                ages: ages.clone(),
                found,
            }
        },
    };
    Box::pin(common.serve(offer, random, work)).await
}

impl Program for People {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON.iter().copied().chain(OWN).chain(KEYS).collect();
        let settings = Settings::load(&path, &known)?;
        configured(&settings)
    }

    fn rules(&self) -> Rules {
        let files = self
            .parties
            .standing
            .as_ref()
            .map_or(&[][..], Standing::files);
        let mut rules = self.parties.common.rules(files);
        if let Some(network) = rules.network.as_mut() {
            let consent = &self.consent.common;
            network
                .listen
                .extend([consent.listen.port(), consent.health.port()]);
            let followed = self.parties.standing.iter().map(Standing::port);
            network.connect.extend(followed);
        }
        rules
    }

    async fn serve(mut self) -> Result<(), StartFault> {
        let (persons, opened) = way();
        self.parties.common.inside = Some(opened);
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        tokio::try_join!(
            Box::pin(parties(self.parties, random.clone())),
            Box::pin(consent(self.consent, persons, random)),
        )?;
        Ok(())
    }
}
