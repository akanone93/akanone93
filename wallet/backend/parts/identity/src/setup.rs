// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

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
use kit_record::Journal;
use kit_request::{Home, ListOwner, Part};
use kit_sandbox::Rules;
use proofs::Keys;

use crate::absent::{NoOutside, NoPin};

pub(crate) struct Identity {
    common: Common,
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
    (module, journal): (Arc<SignIn<NoPin, NoOutside>>, Journal),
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

impl Program for Identity {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let settings = Settings::load(&path, &COMMON)?;
        let invalid = ConfigFault::Invalid("module", "a module with a part");
        let part = Part::home(Module::Identity).ok_or(invalid)?;
        let common = Common::read(&settings, part, "identity")?;
        Ok(Self { common })
    }

    fn rules(&self) -> Rules {
        self.common.rules(&[])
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
            pin_keys: Keys::new(Vec::new()).map_err(|_| StartFault::Keys("no keys"))?,
            releases: Vec::new(),
            watch_key: Vec::new(),
            web: None,
            gateway: None,
            bank: None,
        };
        let module = Arc::new(SignIn::new(
            (
                NoPin,
                NoOutside {
                    tokens: TokenKeys::new(self.common.keys.clone(), home),
                    orders: self.common.orders.clone(),
                },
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
