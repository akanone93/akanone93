// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use configuration::sign::Cell;
use connectors::{ConnectorModule, Ports as _, Storage, Trust};
use kit_contract::Module;
use kit_db::Principal;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::{COMMON, Common, Offer, hex};
use kit_program::run::{Program, StartFault};
use kit_request::Part;
use kit_sandbox::Rules;
use proofs::Word as _;

use crate::ports::{Absent, nobody};
use crate::release::{self, Loaded};
use crate::remote::Remote;

/// How long a step of the registration waits before it is tried again.
const AGAIN: Duration = Duration::from_millis(500);
/// The time between two health checks.
const CHECK: Duration = Duration::from_secs(2);

pub(crate) struct Connector {
    common: Common,
    institution: String,
    /// The release file and the address of the program of its connector; without them the
    /// part holds no connector.
    release: Option<(PathBuf, SocketAddr)>,
}

/// The file `content` in the folder of keys: the key of the hashes of contents, 64 hex digits.
fn content_key(folder: &Path) -> Option<[u8; 32]> {
    let text = std::fs::read_to_string(folder.join("content")).ok()?;
    let bytes = hex(text.strip_suffix('\n').unwrap_or(&text))?;
    <[u8; 32]>::try_from(bytes).ok()
}

/// The program of the connector, its release and the keys that prove it.
type Reached = (Remote, Loaded, Arc<configuration::sign::KeyList>);

impl Connector {
    /// The connector of the release file. A file without its signatures, a foreign one and a
    /// simulator in `live` end the start.
    fn reached(&self, cell: &Cell) -> Result<Option<Reached>, StartFault> {
        let Some((file, address)) = &self.release else {
            return Ok(None);
        };
        let copy = Cell {
            id: cell.id,
            institution: cell.institution.clone(),
            environment: cell.environment.clone(),
        };
        let signers = release::trust(&self.common.keys, copy)
            .ok_or(StartFault::Keys("the list of trusted keys"))?;
        let loaded = release::load(file, &signers)
            .ok_or(StartFault::Keys("the release of the connector"))?;
        let home = self.common.home;
        let remote = Remote {
            source: self.common.source()?,
            home,
            address: *address,
            connector: loaded.registration.connector_id.clone(),
            version: loaded.signed.content.release.clone(),
            boundaries: kit_flow::Boundaries::default(),
        };
        let simulator = loaded.simulator || loaded.registration.program == remote.expected();
        if home.env == proofs::Env::Live && simulator {
            return Err(StartFault::Serve("a simulator is refused in `live`"));
        }
        Ok(Some((remote, loaded, Arc::new(signers))))
    }
}

/// Hands the program its configuration, takes over the release and then checks the health of
/// the connector for as long as the program runs. What fails is tried again.
async fn register(
    module: Arc<ConnectorModule>,
    ports: Arc<Absent>,
    reached: Option<(Remote, Loaded)>,
) {
    let Some((remote, loaded)) = reached else {
        return std::future::pending().await;
    };
    loop {
        if remote.configure(&loaded.document).await {
            let mut ctx = ports.context();
            let taken =
                module.register(&mut ctx, &loaded.registration, loaded.r#use, &loaded.signed);
            if taken.await.is_ok() {
                break;
            }
        }
        tokio::time::sleep(AGAIN).await;
    }
    loop {
        // A program that was started again holds nothing until it is told.
        remote.configure(&loaded.document).await;
        let mut ctx = ports.context();
        // A check that fails leaves the health as it is, and the next one tries again.
        drop(
            module
                .check(&mut ctx, &loaded.registration.connector_id)
                .await,
        );
        tokio::time::sleep(CHECK).await;
    }
}

impl Program for Connector {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let own = ["cell.institution", "release.file", "program.address"];
        let known: Vec<&str> = COMMON.iter().copied().chain(own).collect();
        let settings = Settings::load(&path, &known)?;
        let invalid = ConfigFault::Invalid("module", "a module with a part");
        let part = Part::home(Module::Connectors).ok_or(invalid)?;
        Ok(Self {
            common: Common::read(&settings, part, "connector")?,
            institution: settings.text("cell.institution")?.to_owned(),
            release: match settings.text("release.file") {
                Ok(_) => Some((
                    settings.path("release.file")?,
                    settings.address("program.address")?,
                )),
                Err(_) => None,
            },
        })
    }

    fn rules(&self) -> Rules {
        let Some((file, program)) = &self.release else {
            return self.common.rules(&[]);
        };
        let mut rules = self.common.rules(&[file.clone(), release::signature(file)]);
        if let Some(network) = &mut rules.network {
            network.connect.push(program.port());
        }
        rules
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        let key = content_key(&self.common.keys)
            .ok_or(StartFault::Keys("the key of the hashes of contents"))?;
        let database = self.common.database(random.as_ref())?;
        self.common
            .check(Storage, &database, random.as_ref(), connectors::QUERIES)
            .await?;
        let home = self.common.home;
        let cell = Cell {
            id: home.cell,
            institution: self.institution.clone(),
            environment: home.env.write(),
        };
        let reached = self.reached(&cell)?;
        let signers = match &reached {
            Some((_, _, signers)) => signers.clone(),
            None => Arc::new(nobody(cell)),
        };
        let trust = Trust {
            cell: proofs::CellId::read(&home.cell.to_string())
                .map_err(|_| StartFault::Serve("the cell"))?,
            env: home.env,
            engine: home.identity(Part::Shared("engine")),
            part: home.identity(home.part),
            watch: home.identity(Part::Shared("watch")),
            guard: home.identity(Part::Shared("guard")),
            keys: proofs::Keys::new(Vec::new())
                .map_err(|_| StartFault::Keys("the keys of statements"))?,
        };
        let ports = Absent {
            database: database.clone(),
            random: random.clone(),
            principal: Principal::parse("program")
                .map_err(|_| StartFault::Serve("the principal"))?,
            signers,
            trust: Arc::new(trust),
            reached: reached.as_ref().map(|r| r.0.clone()),
            orders: self.common.orders.clone(),
        };
        let ports = Arc::new(ports);
        let module = Arc::new(ConnectorModule::new(
            Arc::new(SystemClock),
            random.clone(),
            ports.clone(),
            &key,
        ));
        let registering = register(module.clone(), ports, reached.map(|r| (r.0, r.1)));
        let offer = Offer {
            database,
            module: Storage,
            service: "wallet.v1.ConnectorService",
            operations: connectors::OPERATIONS,
            door: move |host| connectors::DbDoor(module.clone(), host),
        };
        Box::pin(self.common.serve(offer, random, registering)).await
    }
}
