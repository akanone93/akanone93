// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use configuration::checks::Documents;
use configuration::pack::Pack;
use configuration::sign::{Cell, Changes, KeyList, Outcome, Pending, Proposal, Unreachable};
use configuration::{Compile, Configuration, QUERIES, Reader, Rulebook, Storage};
use kit_contract::Module;
use kit_db::Database;
use kit_ids::{Clock, Random, StaffChangeId, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::jobs::done;
use kit_program::part::{COMMON, Common, Offer, context, hex};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;
use proofs::Word as _;

const SERVICE: &str = "wallet.v1.ConfigService";
const OWN: [&str; 3] = ["cell.institution", "pack.file", "pack.base"];

pub(crate) struct Staff {
    common: Common,
    institution: String,
    pack: PathBuf,
    base: Option<PathBuf>,
}

fn configured(settings: &Settings) -> Result<Staff, ConfigFault> {
    let part = Part::Own("staff", kit_contract::Module::Configuration);
    Ok(Staff {
        common: Common::read(settings, part, "staff")?,
        institution: settings.text("cell.institution")?.to_owned(),
        pack: settings.path("pack.file")?,
        base: match settings.text("pack.base") {
            Ok(_) => Some(settings.path("pack.base")?),
            Err(_) => None,
        },
    })
}

/// The lines `release-line <hex>`, `loosen-wait <seconds>` and `staff <signer> <key> <hex>`.
/// Anything else, and anything twice, is refused.
fn trust(folder: &Path, cell: Cell) -> Option<KeyList> {
    let text = std::fs::read_to_string(folder.join("trust")).ok()?;
    let (mut release_line, mut wait, mut keys) = (None, None, BTreeMap::new());
    for line in text.lines().filter(|line| !line.is_empty()) {
        let words: Vec<&str> = line.split(' ').collect();
        let doubled = match words.as_slice() {
            ["release-line", key] => release_line.replace(hex(key)?).is_some(),
            ["loosen-wait", seconds] => wait.replace(seconds.parse().ok()?).is_some(),
            ["staff", signer, id, key] => {
                let of = ((*signer).to_owned(), (*id).to_owned());
                let key = hex(key)?;
                // One key for two persons would let one person sign twice.
                let shared = keys.values().any(|known| *known == key);
                keys.insert(of, key).is_some() || shared
            }
            _ => return None,
        };
        if doubled {
            return None;
        }
    }
    Some(KeyList {
        cell,
        keys,
        release_line: release_line?,
        loosen_wait: Duration::from_secs(wait?),
    })
}

/// This program hands the documents on and carries out no movement, so it makes no rules of
/// them. It refuses prices and limits that `pricing-limits` cannot read: no program that
/// follows it could use them.
struct Readable;

impl Compile for Readable {
    fn compile(&self, documents: &Documents) -> Result<Rulebook, String> {
        for ((kind, name), document) in documents {
            let read = match kind.as_str() {
                "fees" => pricing_limits::fees(document).is_ok(),
                "limits" => pricing_limits::limits(document).is_ok(),
                _ => true,
            };
            if !read {
                return Err(format!("{kind}/{name}"));
            }
        }
        Ok(Rulebook::new())
    }
}

/// The signature beside a file of the release.
fn signature(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".sig");
    name.into()
}

/// The country pack, only with the signature of the release line beside each file.
fn pack(own: &Path, base: Option<&Path>, trust: &KeyList) -> Option<Pack> {
    let read = |file: &Path| {
        let signed = std::fs::read_to_string(signature(file)).ok()?;
        Some((std::fs::read(file).ok()?, hex(signed.trim_end())?))
    };
    let own = read(own)?;
    let base = match base {
        Some(file) => Some(read(file)?),
        None => None,
    };
    let base = base.as_ref().map(|(b, s)| (b.as_slice(), s.as_slice()));
    Pack::load_signed((&own.0, &own.1), base, trust).ok()
}

/// The module `staff` is not reachable: no change is opened or counted as signed.
struct NoChanges;

impl Changes for NoChanges {
    fn prepare(&self, _: Proposal) -> Pending<'_, StaffChangeId> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
    fn outcome(&self, _: StaffChangeId) -> Pending<'_, Outcome> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
}

impl Staff {
    async fn module(
        &self,
        database: &Database,
        random: Arc<dyn Random>,
        trust: KeyList,
        pack: Pack,
    ) -> Result<(Configuration, Arc<Reader>), StartFault> {
        let queries: Vec<_> = QUERIES.iter().flat_map(|q| q.iter().copied()).collect();
        let queries: &[_] = &queries;
        self.common
            .check(Storage, database, random.as_ref(), queries)
            .await?;
        let unavailable = || StartFault::Database("not reachable");
        let mut ctx =
            context(database, random.as_ref(), "configuration").ok_or_else(unavailable)?;
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let started = Reader::start(
            &mut ctx,
            pack,
            Arc::new(Readable),
            clock.clone(),
            Arc::new(trust),
        );
        let reader = Arc::new(
            started
                .await
                .map_err(|_| StartFault::Serve("no valid configuration is in force"))?,
        );
        let module = Configuration::new(reader.clone(), clock, random, Arc::new(NoChanges))
            .tried_by(rulings::unusable);
        Ok((module, reader))
    }
}

impl Program for Staff {
    fn configure() -> Result<Self, StartFault> {
        let path = std::env::args_os().nth(1).ok_or(ConfigFault::File)?;
        let known: Vec<&'static str> = COMMON.iter().chain(&OWN).copied().collect();
        let settings = Settings::load(Path::new(&path), &known)?;
        Ok(configured(&settings)?)
    }

    fn rules(&self) -> Rules {
        let files = std::iter::once(&self.pack).chain(&self.base);
        let files: Vec<_> = files.flat_map(|f| [f.clone(), signature(f)]).collect();
        self.common.rules(&files)
    }

    async fn serve(mut self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let cell = Cell {
            id: self.common.home.cell,
            institution: self.institution.clone(),
            environment: self.common.home.env.write(),
        };
        let trust =
            trust(&self.common.keys, cell).ok_or(StartFault::Keys("the list of trusted keys"))?;
        let pack = pack(&self.pack, self.base.as_deref(), &trust)
            .ok_or(StartFault::Keys("the country pack"))?;
        let database = self.common.database(random.as_ref())?;
        let (module, reader) = self.module(&database, random.clone(), trust, pack).await?;
        let module = Arc::new(module);
        let refresh = {
            let (database, random) = (database.clone(), random.clone());
            async move {
                loop {
                    tokio::time::sleep(configuration::POLL_INTERVAL).await;
                    if let Some(mut ctx) = context(&database, random.as_ref(), "configuration") {
                        // A failure keeps the last snapshot, which goes stale by itself.
                        drop(reader.refresh(&mut ctx).await);
                    }
                }
            }
        };
        let alerts = self.common.alerts(Module::Configuration, &random)?;
        self.common
            .delivers::<configuration::ConfigEvent>(&database, &alerts)?;
        let jobs = self
            .common
            .jobs(Module::Configuration, &database, &alerts, &random);
        let work = kit_program::jobs!(jobs, module;
            activate_due => |ctx| done(module.activate_due(&mut ctx).await);
            check_calendar => |ctx| done(module.check_calendar(&mut ctx).await);
        );
        let work = async move {
            tokio::join!(refresh, work);
        };
        let offer = Offer {
            database,
            module: Storage,
            service: SERVICE,
            operations: configuration::OPERATIONS,
            door: move |host| configuration::DbDoor(module.clone(), host),
        };
        Box::pin(self.common.serve(offer, random, work)).await
    }
}
