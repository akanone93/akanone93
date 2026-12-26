// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use identity::{Secrets, Settings as Rulings, SignIn, Storage, Trust};
use kit_contract::Module;
use kit_db::Database;
use kit_flow::Boundaries;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::lists::{Given, Giver, Source};
use kit_program::part::{COMMON, Common, Offer, context, hex};
use kit_program::publish::{ListSigner, PUBLISH_EVERY, watch_keys};
use kit_program::run::{Program, StartFault};
use kit_program::signing::TokenKeys;
use kit_program::tls::CertificateSource;
use kit_record::Journal;
use kit_request::{Home, ListOwner, Part};
use kit_sandbox::Rules;
use proofs::{Keys, Word as _};

use crate::absent::Ports;
use crate::releases;
use crate::remote::{Addresses, Peers, RemotePin};
use crate::sim::SimCheck;
use crate::sms::SendKeys;

/// The settings of this program alone: where the programs that it asks listen, and the signed
/// file of approved releases.
const OWN: [&str; 7] = [
    "connector.address",
    "sim.connector",
    "messages.address",
    "pin.address",
    "guard.address",
    "people.address",
    "releases.file",
];

pub(crate) struct Identity {
    common: Common,
    addresses: Addresses,
    /// Without it no release is approved, so no confirmation of a phone holds.
    releases: Option<PathBuf>,
    /// The connector of `sim_status`, until the snapshot names it; without it no SIM is
    /// known.
    sim: Option<String>,
}

/// An address that is not set is no fault; one that cannot be read is.
fn address(settings: &Settings, name: &'static str) -> Result<Option<SocketAddr>, ConfigFault> {
    match settings.text(name) {
        Ok(_) => settings.address(name).map(Some),
        Err(_) => Ok(None),
    }
}

/// The public keys of the PIN service in the file `pin-proof`, `<name> <hex>` for each; none
/// without the file, so that no PIN proof is taken.
fn pin_keys(folder: &Path, home: Home) -> Option<Keys> {
    let text = match std::fs::read_to_string(folder.join("pin-proof")) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return None,
    };
    let cell = proofs::CellId::read(&home.cell.to_string()).ok()?;
    let issuer = proofs::Text::read(&home.identity(Part::Shared("pin"))).ok()?;
    let key = |line: &str| {
        let (name, public) = line.split_once(' ')?;
        let name = proofs::Text::read(name).ok()?;
        let public = hex(public)?;
        let (issuer, cell) = (issuer.clone(), cell.clone());
        let algorithm = proofs::Algorithm::Es256;
        proofs::Key::new::<proofs::PinProof>(name, algorithm, issuer, cell, home.env, &public).ok()
    };
    let lines = text.lines().filter(|line| !line.is_empty());
    Keys::new(lines.map(key).collect::<Option<Vec<_>>>()?).ok()
}

/// The file `module` in the folder of keys: `hash <64 hex>` and `seal <64 hex>`.
fn secrets(folder: &Path) -> Option<Secrets> {
    let text = std::fs::read_to_string(folder.join("module")).ok()?;
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    let [hash, seal] = lines.as_slice() else {
        return None;
    };
    let key = |line: &str, name: &str| {
        let value = line.strip_prefix(name)?.strip_prefix(' ')?;
        <[u8; 32]>::try_from(hex(value)?).ok()
    };
    Secrets::new(&key(hash, "hash")?, &key(seal, "seal")?)
}

/// The lists of this module, as this program gives them to itself.
struct Own(Database);

impl Giver for Own {
    fn give(&self, from: i64) -> Given<'_> {
        Box::pin(async move {
            let mut ctx = context(&self.0, &SystemRandom, "program")?;
            identity::lists_from(&mut ctx, from).await.ok()
        })
    }
}

/// Makes the next list again and again. A list that cannot be made changes nothing; every part
/// refuses once its last one is 5 s old.
async fn publish(
    database: Database,
    (home, signer): (Home, ListSigner),
    (module, journal): (Arc<SignIn<RemotePin, Ports>>, Journal),
) {
    let boundaries = Boundaries::default();
    let mut told = None;
    loop {
        if let Some(mut ctx) = context(&database, &SystemRandom, "program") {
            let sign = |bytes: &[u8]| signer.sign(bytes);
            drop(identity::publish_list(&mut ctx, &boundaries, home, &sign).await);
            // What is left is forgotten in the next round.
            drop(module.forget_attempts(&mut ctx).await);
            if let Some(ready) = module.ready_keys(&mut ctx).await {
                watch_keys((&journal, Storage, &boundaries), &mut ctx, ready, &mut told).await;
            }
        }
        tokio::time::sleep(PUBLISH_EVERY).await;
    }
}

impl Identity {
    /// A file that is named and does not hold keeps the program from serving.
    fn approved(&self) -> Result<Vec<proofs::Release>, StartFault> {
        let Some(file) = &self.releases else {
            return Ok(Vec::new());
        };
        let home = self.common.home;
        releases::load(
            file,
            &self.common.keys,
            &home.cell.to_string(),
            &home.env.write(),
        )
        .ok_or(StartFault::Keys("the signed list of releases"))
    }
}

impl Program for Identity {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&str> = COMMON.iter().copied().chain(OWN).collect();
        let settings = Settings::load(&path, &known)?;
        let invalid = ConfigFault::Invalid("module", "a module with a part");
        let part = Part::home(Module::Identity).ok_or(invalid)?;
        let common = Common::read(&settings, part, "identity")?;
        let addresses = Addresses {
            pin: address(&settings, "pin.address")?,
            guard: address(&settings, "guard.address")?,
            people: address(&settings, "people.address")?,
            messages: address(&settings, "messages.address")?,
            connector: address(&settings, "connector.address")?,
        };
        let releases = match settings.text("releases.file") {
            Ok(_) => Some(settings.path("releases.file")?),
            Err(_) => None,
        };
        Ok(Self {
            common,
            addresses,
            releases,
            sim: settings.text("sim.connector").ok().map(str::to_owned),
        })
    }

    fn rules(&self) -> Rules {
        let files: Vec<PathBuf> = self.releases.iter().cloned().collect();
        let signatures = self.releases.iter().map(|file| releases::signature(file));
        let files: Vec<PathBuf> = files.into_iter().chain(signatures).collect();
        let mut rules = self.common.rules(&files);
        if let Some(network) = rules.network.as_mut() {
            let a = self.addresses;
            let asked = [a.pin, a.guard, a.people, a.messages, a.connector]
                .into_iter()
                .flatten();
            network.connect.extend(asked.map(|address| address.port()));
        }
        rules
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let secrets =
            secrets(&self.common.keys).ok_or(StartFault::Keys("the keys of the module"))?;
        let signer =
            ListSigner::load(&self.common.keys).ok_or(StartFault::Keys("the key of lists"))?;
        let database = self.common.database(random.as_ref())?;
        self.common
            .check(Storage, &database, random.as_ref(), identity::QUERIES)
            .await?;
        let home = self.common.home;
        let trust = Trust {
            cell: home.cell,
            env: home.env,
            pin_issuer: home.identity(Part::Shared("pin")),
            audience: home.identity(home.part),
            pin_keys: pin_keys(&self.common.keys, home)
                .ok_or(StartFault::Keys("the keys of the PIN service"))?,
            releases: self.approved()?,
            watch_key: Vec::new(),
            web: None,
            gateway: None,
            bank: None,
        };
        let source: Arc<dyn CertificateSource> = self.common.source()?;
        let peers = Peers::new(&source, home, self.addresses);
        let sim = match &self.sim {
            Some(connector) => Some(
                SimCheck::load(&self.common.keys, connector, random.clone())
                    .ok_or(StartFault::Keys("the key of the hashes of contents"))?,
            ),
            None => None,
        };
        let module = Arc::new(SignIn::new(
            (
                RemotePin::new(source.clone(), home, self.addresses.pin),
                Ports(
                    TokenKeys::new(self.common.keys.clone(), home),
                    self.common.orders.clone(),
                    peers,
                    SendKeys::load(&self.common.keys)
                        .ok_or(StartFault::Keys("the keys of the module"))?,
                    sim,
                ),
            ),
            secrets,
            trust,
            Rulings::default(),
            (Arc::new(SystemClock), random.clone()),
        ));
        let local = vec![Source {
            owner: ListOwner::Identity,
            giver: Arc::new(Own(database.clone())),
        }];
        let work = publish(
            database.clone(),
            (home, signer),
            (module.clone(), self.common.journal(random.as_ref())?),
        );
        let offer = Offer {
            database,
            module: Storage,
            service: "wallet.v1.IdentityService",
            operations: identity::OPERATIONS,
            door: move |host| identity::DbDoor(module.clone(), host),
        };
        Box::pin(self.common.serve_owner(offer, random, work, local)).await
    }
}
