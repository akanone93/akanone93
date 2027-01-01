// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the program is made of: its settings, its two entrances, its keys and the ways onward.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use api::connect::{LONGEST_LIFE, Line, server};
use api::{ASSERTION_LIFE, Api, CLOCK_DIFFERENCE, Config, Outer, Registered, TokenKeys};
use kit_contract::Assurance;
use kit_edge::routes::operations;
use kit_edge::setup::{COMMON, Common, Stop, bound, floods};
use kit_ids::{Clock as _, SystemClock, SystemRandom};
use kit_request::{EdgePart, LONGEST_AGE, ListOwner};
use kit_sandbox::Rules;
use kit_wire::config::{ConfigFault, Settings};
use kit_wire::health;
use kit_wire::public::{Bounds, Entry, PublicCertificate as _, serve, serve_entry};
use kit_wire::run::{Program, StartFault};
use kit_wire::tls::{PublicFolder, Time};
use rustls::ServerConfig;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

use super::calls::{Calls, Door, Entrance};
use super::folder::{ChannelFolder, PlatformFile};
use super::once::Once;

/// The settings beside the common ones.
const OWN: [&str; 12] = [
    "gateway.listen",
    "gateway.folder",
    "gateway.peer",
    "second.listen",
    "second.folder",
    "channel.folder",
    "platform.keys",
    "platform.issuer",
    "platform.audience",
    "platform.org",
    "platform.app",
    "platform.env",
];
/// The largest call (`api.maxBodySize`).
const MOST: usize = 262_144;
/// How long a refusal that must not be told apart waits.
const REFUSAL: Duration = Duration::from_millis(150);
/// How often the channel keys are read again.
const TURN: Duration = Duration::from_secs(30);
/// How long, in milliseconds, the TLS of the gateway's line is kept before its files are read again.
const LINE: i64 = 30_000;

/// The program.
pub(crate) struct ApiProgram {
    common: Common,
    gateway: (SocketAddr, PathBuf, String),
    second: (SocketAddr, PathBuf),
    channel: PathBuf,
    platform_keys: PathBuf,
    platform: Registered,
}

/// The TLS of the gateway's line: both sides show a certificate that lives at most a day, so
/// the files of the own one are read again and again.
fn line(folder: PathBuf, peer: String) -> Entry {
    type Kept = Option<(i64, Arc<ServerConfig>)>;
    let kept: Mutex<Kept> = Mutex::new(None);
    Arc::new(move || {
        let now = SystemClock.now().unix_millis();
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((read, config)) = kept.as_ref()
            && (0..LINE).contains(&now.saturating_sub(*read))
        {
            return Some(config.clone());
        }
        let own = folder.join("identity.pem");
        let chain: Result<Vec<_>, _> = CertificateDer::pem_file_iter(&own).ok()?.collect();
        let line = Line {
            peer: peer.clone(),
            authority: CertificateDer::from_pem_file(folder.join("authority.pem")).ok()?,
            longest_life: LONGEST_LIFE,
        };
        let key = PrivateKeyDer::from_pem_file(&own).ok()?;
        let config = Arc::new(server(&line, chain.ok()?, key).ok()?);
        *kept = Some((now, config.clone()));
        Some(config)
    })
}

/// The longest time that an ID has to be remembered, in milliseconds.
fn longest() -> i64 {
    let life = LONGEST_AGE.max(ASSERTION_LIFE);
    let all = life.saturating_add(CLOCK_DIFFERENCE.max(Duration::from_secs(1)));
    i64::try_from(all.as_millis()).unwrap_or(i64::MAX)
}

impl Program for ApiProgram {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON.into_iter().chain(OWN).collect();
        let settings = Settings::load(&path, &known)?;
        let text = |name| settings.text(name).map(str::to_owned);
        Ok(Self {
            common: Common::read(&settings, EdgePart::Api)?,
            gateway: (
                settings.address("gateway.listen")?,
                settings.path("gateway.folder")?,
                text("gateway.peer")?,
            ),
            second: (
                settings.address("second.listen")?,
                settings.path("second.folder")?,
            ),
            channel: settings.path("channel.folder")?,
            platform_keys: settings.path("platform.keys")?,
            platform: Registered {
                issuer: text("platform.issuer")?,
                audience: text("platform.audience")?,
                org: text("platform.org")?,
                app: text("platform.app")?,
                env: text("platform.env")?,
            },
        })
    }

    fn rules(&self) -> Rules {
        let folders = [
            &self.gateway.1,
            &self.second.1,
            &self.channel,
            &self.platform_keys,
        ];
        let listen = [self.gateway.0, self.second.0];
        self.common.rules(&folders, &listen)
    }

    async fn serve(self) -> Result<(), StartFault> {
        let entry = line(self.gateway.1.clone(), self.gateway.2.clone());
        if entry().is_none() {
            return Err(StartFault::Keys("the certificate for the gateway"));
        }
        let public = Arc::new(PublicFolder::new(self.second.1.clone()));
        if public.now().is_none() {
            return Err(StartFault::Keys("the public certificate"));
        }
        let (health, grace) = (self.common.health, self.common.grace);
        let ground = self.common.ground(ListOwner::Identity)?;
        let (copy, owner, sound) = (ground.copy, ground.owner, ground.sound);
        let time: Time = Arc::new(SystemClock);
        let asked = copy.clone();
        let token_keys: TokenKeys = Box::new(move || asked.token_keys());
        let config = Config {
            setup: ground.setup,
            platform: self.platform.clone(),
            floor: Assurance::Al0,
            ussd: Vec::new(),
            most: MOST,
            refusal_floor: REFUSAL,
        };
        let outer = Outer {
            platform_keys: PlatformFile(self.platform_keys.clone()),
            shared: Once::new(time.clone(), longest()),
            token_keys,
            registers: copy.clone(),
            operations: operations(EdgePart::Api),
            random: Arc::new(SystemRandom),
        };
        let calls = Arc::new(Calls {
            api: Api::new(config, outer),
            onward: ground.onward,
            floods: floods()?,
            most: MOST,
        });
        let folder = ChannelFolder(self.channel);
        // A fault shows in the answers, which stay refusals; the next turn reads again.
        let turned = calls.clone();
        let turning = async move {
            loop {
                let _ = turned.api.turn_keys(&folder, SystemClock.now());
                tokio::time::sleep(TURN).await;
            }
        };
        let gateway = bound(self.gateway.0, "the address for the gateway").await?;
        let second = bound(self.second.0, "the second address").await?;
        let own = bound(health, "the address of its health").await?;
        let stop = Stop::default();
        let door = |entrance| Door {
            calls: calls.clone(),
            entrance,
        };
        // The gateway is few addresses for everybody; its phones are counted one by one.
        let line = Bounds {
            connections: 1_024,
            per_address: 512,
            per_minute: 1_000_000,
            time: Duration::from_secs(30),
        };
        let open = Bounds {
            connections: 4_096,
            per_address: 64,
            per_minute: 3_000,
            time: Duration::from_secs(30),
        };
        let (near, far) = (door(Entrance::Gateway), door(Entrance::Second));
        let near = serve_entry(
            near,
            (entry, time.clone()),
            line,
            gateway,
            stop.told(),
            grace,
        );
        let far = serve(far, (public, time), open, second, stop.told(), grace);
        tokio::select! {
            () = health::serve(stop.health(&copy, sound), own) => Err(StartFault::Serve("its health")),
            () = turning => Ok(()),
            () = owner.follow(&copy) => Ok(()),
            () = stop.listen() => Ok(()),
            ended = async { tokio::try_join!(near, far) } => {
                ended.map(drop).map_err(|_| StartFault::Serve("TLS"))
            }
        }
    }
}
