// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::{Module, SessionToken};
use kit_db::Database;
use kit_flow::Boundaries;
use kit_ids::{Random, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::lists::{Given, Giver, Source};
use kit_program::part::{COMMON, Common, Offer, context, hex};
use kit_program::publish::{ListSigner, PUBLISH_EVERY, watch_keys};
use kit_program::run::{Program, StartFault};
use kit_record::Journal;
use kit_request::{Home, ListOwner, Part};
use kit_sandbox::Rules;
use staff::{
    Attested, DirectoryReport, Loaded, Outside, Secrets, StaffModule, Storage, TokenClaims, Trust,
};

pub(crate) struct Access {
    common: Common,
}

/// Nothing outside is reachable yet: no settings, no signer of tokens, no directory, no watch.
struct Absent;

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Outside for Absent {
    fn settings(&self) -> Option<Loaded> {
        None
    }
    async fn token(&self, _: &TokenClaims, _: &str) -> Option<SessionToken> {
        None
    }
    fn attested(&self, _: &[u8], _: &[u8; 32]) -> Option<Attested> {
        None
    }
    fn reports(&self) -> Option<Vec<DirectoryReport>> {
        None
    }
    fn stopped(&self) -> Option<Vec<[u8; 32]>> {
        None
    }
    fn watched(&self) -> bool {
        false
    }
}

/// The lists of this module, as this program gives them to itself.
struct Own(Database);

impl Giver for Own {
    fn give(&self, from: i64) -> Given<'_> {
        Box::pin(async move {
            let mut ctx = context(&self.0, &SystemRandom, "program")?;
            staff::lists_from(&mut ctx, from).await.ok()
        })
    }
}

/// Makes the next list again and again. A list that cannot be made changes nothing; every part
/// refuses once its last one is 5 s old.
async fn publish(
    database: Database,
    (home, signer): (Home, ListSigner),
    (module, journal): (Arc<StaffModule<Absent>>, Journal),
) {
    let boundaries = Boundaries::default();
    let mut told = None;
    loop {
        if let Some(mut ctx) = context(&database, &SystemRandom, "program") {
            let sign = |bytes: &[u8]| signer.sign(bytes);
            staff::publish_list(&mut ctx, &boundaries, home, &sign)
                .await
                .ok();
            if let Some(ready) = module.ready_keys(&mut ctx).await {
                watch_keys((&journal, Storage, &boundaries), &mut ctx, ready, &mut told).await;
            }
        }
        tokio::time::sleep(PUBLISH_EVERY).await;
    }
}

impl Program for Access {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let settings = Settings::load(&path, &COMMON)?;
        let invalid = ConfigFault::Invalid("module", "a module with a part");
        let part = Part::home(Module::Staff).ok_or(invalid)?;
        let common = Common::read(&settings, part, "staff")?;
        Ok(Self { common })
    }

    fn rules(&self) -> Rules {
        self.common.rules(&[])
    }

    async fn serve(self) -> Result<(), StartFault> {
        let random: Arc<dyn Random> = Arc::new(SystemRandom);
        // The key of the module: 64 hex in the file `module` of the folder of keys.
        let secrets = std::fs::read_to_string(self.common.keys.join("module"))
            .ok()
            .and_then(|text| Secrets::new(&hex(text.trim_end())?))
            .ok_or(StartFault::Keys("the keys of the module"))?;
        let signer =
            ListSigner::load(&self.common.keys).ok_or(StartFault::Keys("the key of lists"))?;
        let database = self.common.database(random.as_ref())?;
        self.common
            .check(Storage, &database, random.as_ref(), staff::QUERIES)
            .await?;
        let home = self.common.home;
        // No security key is registered through this program: no site and no model.
        let trust = Trust {
            cell: home.cell,
            relying_party: String::new(),
            portal: String::new(),
            console: String::new(),
            models: Vec::new(),
        };
        let module = Arc::new(StaffModule::new(
            Absent,
            secrets,
            trust,
            (Arc::new(SystemClock), random.clone()),
        ));
        let local = vec![Source {
            owner: ListOwner::Staff,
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
            service: "wallet.v1.StaffService",
            operations: staff::OPERATIONS,
            door: move |host| staff::DbDoor(module.clone(), host),
        };
        Box::pin(self.common.serve_owner(offer, random, work, local)).await
    }
}
