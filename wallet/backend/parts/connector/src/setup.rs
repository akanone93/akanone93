// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use configuration::sign::Cell;
use connectors::{ConnectorModule, Storage, Trust};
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

pub(crate) struct Connector {
    common: Common,
    institution: String,
}

/// The file `content` in the folder of keys: the key of the hashes of contents, 64 hex digits.
fn content_key(folder: &Path) -> Option<[u8; 32]> {
    let text = std::fs::read_to_string(folder.join("content")).ok()?;
    let bytes = hex(text.strip_suffix('\n').unwrap_or(&text))?;
    <[u8; 32]>::try_from(bytes).ok()
}

impl Program for Connector {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let own = ["cell.institution"];
        let known: Vec<&str> = COMMON.iter().copied().chain(own).collect();
        let settings = Settings::load(&path, &known)?;
        let invalid = ConfigFault::Invalid("module", "a module with a part");
        let part = Part::home(Module::Connectors).ok_or(invalid)?;
        Ok(Self {
            common: Common::read(&settings, part, "connector")?,
            institution: settings.text("cell.institution")?.to_owned(),
        })
    }

    fn rules(&self) -> Rules {
        self.common.rules(&[])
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
            signers: Arc::new(nobody(cell)),
            trust: Arc::new(trust),
        };
        let module = Arc::new(ConnectorModule::new(
            Arc::new(SystemClock),
            random.clone(),
            Arc::new(ports),
            &key,
        ));
        let offer = Offer {
            database,
            module: Storage,
            service: "wallet.v1.ConnectorService",
            operations: connectors::OPERATIONS,
            door: move |host| connectors::DbDoor(module.clone(), host),
        };
        self.common
            .serve(offer, random, std::future::pending())
            .await
    }
}
