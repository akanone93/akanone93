// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start of this program.

use std::path::PathBuf;
use std::sync::Arc;

use kit_contract::{Module, SessionToken};
use kit_db::Database;
use kit_flow::Boundaries;
use kit_ids::{Clock as _, Random, SystemClock, SystemRandom};
use kit_program::config::{ConfigFault, Settings};
use kit_program::jobs::done;
use kit_program::lists::{Given, Giver, Rights, Source};
use kit_program::orders::Orders;
use kit_program::part::{COMMON, Common, Offer, context, hex};
use kit_program::publish::{ListSigner, PUBLISH_EVERY, watch_keys};
use kit_program::run::{Program, StartFault};
use kit_program::signing::TokenKeys;
use kit_record::Journal;
use kit_request::{Home, ListOwner, Part};
use kit_sandbox::Rules;
use proofs::{SessionId, StaffId, StaffSession, Word as _};
use staff::{
    Attested, DirectoryReport, Loaded, Outside, Secrets, StaffModule, Storage, TokenClaims, Trust,
};

pub(crate) struct Access {
    common: Common,
}

/// The life of a session token (staff.md §4.1).
const TOKEN_LIFE: u64 = 5 * 60 * 1000;

/// The sides of the module in this program. The maker's certificate of a new key and the staff
/// directory have no source in this build and are refused.
struct Real {
    /// The stop orders of the watch.
    orders: Arc<Orders>,
    /// Signs the session tokens.
    tokens: TokenKeys,
    /// The file by which the installation states that the institution has changed no setting
    /// of staff. Without it there are no settings, and nobody signs in.
    unchanged: PathBuf,
}

/// The bytes of a text of base64url without padding.
fn from_url(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let (mut held, mut bits) = (0_u32, 0_u32);
    for character in text.bytes() {
        let value = match character {
            b'A'..=b'Z' => character.checked_sub(b'A')?,
            b'a'..=b'z' => character.checked_sub(b'a')?.checked_add(26)?,
            b'0'..=b'9' => character.checked_sub(b'0')?.checked_add(52)?,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        held = (held.checked_shl(6)? | u32::from(value)) & 0xFFFF;
        bits = bits.checked_add(6)?;
        if let Some(rest) = bits.checked_sub(8) {
            bytes.push(u8::try_from(held.checked_shr(rest)? & 0xFF).ok()?);
            bits = rest;
        }
    }
    Some(bytes)
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the key lies in a file; the port is for a key service"
)]
impl Outside for Real {
    fn settings(&self) -> Option<Loaded> {
        self.unchanged.try_exists().ok().filter(|there| *there)?;
        Some(Loaded {
            version: None,
            read_at: SystemClock.now(),
        })
    }
    async fn token(&self, claims: &TokenClaims, signer: &str) -> Option<SessionToken> {
        let body = StaffSession {
            subject: StaffId::read(&claims.staff.to_string()).ok()?,
            session: SessionId::read(&claims.session.to_string()).ok()?,
            key: claims.browser_key,
        };
        let statement = self.tokens.sign(signer, claims.at, TOKEN_LIFE, &body)?;
        SessionToken::parse(&statement).ok()
    }
    fn attested(&self, _: &[u8], _: &[u8; 32]) -> Option<Attested> {
        None
    }
    fn reports(&self) -> Option<Vec<DirectoryReport>> {
        None
    }
    fn stopped(&self) -> Option<Vec<Vec<u8>>> {
        let names = self.orders.stopped_keys()?;
        // A name that cannot be read makes the whole answer unclear.
        names.iter().map(|name| from_url(name)).collect()
    }
    fn watched(&self) -> bool {
        self.orders.watched()
    }
}

/// The relying party, the two web origins and the models of security keys, from the file `site`
/// of the folder of keys: lines `relying-party`, `portal`, `console` and `model`, each with a
/// value. Without the file no security key is accepted.
fn trust(home: Home, keys: &std::path::Path) -> Trust {
    let text = std::fs::read_to_string(keys.join("site")).unwrap_or_default();
    let all = |name: &'static str| {
        let lines = text.lines().filter_map(|line| line.split_once(' '));
        lines
            .filter(move |(found, _)| *found == name)
            .map(|(_, value)| value.to_owned())
    };
    let one = |name| all(name).next().unwrap_or_default();
    Trust {
        cell: home.cell,
        relying_party: one("relying-party"),
        portal: one("portal"),
        console: one("console"),
        models: all("model").collect(),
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

    fn rights(&self) -> Rights<'_> {
        Box::pin(async move {
            let mut ctx = context(&self.0, &SystemRandom, "program")?;
            staff::rights_answer(&mut ctx).await
        })
    }
}

/// Makes the next list again and again. A list that cannot be made changes nothing; every part
/// refuses once its last one is 5 s old.
async fn publish(
    database: Database,
    (home, signer): (Home, ListSigner),
    (module, journal): (Arc<StaffModule<Real>>, Journal),
) {
    let boundaries = Boundaries::default();
    let mut told = None;
    loop {
        if let Some(mut ctx) = context(&database, &SystemRandom, "program") {
            // Ends the sessions of stopped keys, before the list that tells of them is made.
            module.follow_stops(&mut ctx).await.ok();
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
        let sides = Real {
            orders: self.common.orders.clone(),
            tokens: TokenKeys::new(self.common.keys.clone(), home),
            unchanged: self.common.keys.join("settings-unchanged"),
        };
        let module = Arc::new(StaffModule::new(
            sides,
            secrets,
            trust(home, &self.common.keys),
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
        let alerts = self.common.alerts(Module::Staff, &random)?;
        let jobs = self.common.jobs(Module::Staff, &database, &alerts, &random);
        let ends = kit_program::jobs!(jobs, module;
            follow_time => |ctx| done(module.follow_time(&mut ctx).await);
        );
        let work = async move {
            tokio::join!(work, ends);
        };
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
