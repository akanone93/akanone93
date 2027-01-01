// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A program that is one origin for browsers. `portal` and `business` are this program with
//! another list of modules, another owner of sessions and other pages.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kit_contract::Channel;
use kit_ids::SystemClock;
use kit_request::{EdgePart, ListOwner};
use kit_sandbox::Rules;
use kit_wire::config::{ConfigFault, Settings};
use kit_wire::health;
use kit_wire::public::{Bounds, PublicCertificate, serve};
use kit_wire::run::StartFault;
use kit_wire::tls::{PublicFolder, Time};

use crate::pages::Pages;
use crate::routes::operations;
use crate::setup::{COMMON, Common, Stop, bound, floods};
use crate::site::Site;

/// The settings beside the common ones.
const OWN: [&str; 5] = [
    "site.listen",
    "site.certificate",
    "site.origin",
    "site.pages",
    "site.pictures",
];
/// The largest call (`api.maxBodySize`).
const MOST: usize = 262_144;

/// Which of the two it is.
#[derive(Clone, Copy)]
pub struct Kind {
    /// The part.
    pub edge: EdgePart,
    /// How its persons come.
    pub channel: Channel,
    /// Who signs their sessions.
    pub owner: ListOwner,
}

/// The program.
pub struct Browser {
    kind: Kind,
    common: Common,
    listen: SocketAddr,
    certificate: PathBuf,
    origin: String,
    pages: PathBuf,
    pictures: String,
}

impl Browser {
    /// Reads the settings of the file that the first argument names.
    ///
    /// # Errors
    /// For a setting that is missing or not allowed.
    pub fn configure(kind: Kind) -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let known: Vec<&'static str> = COMMON.into_iter().chain(OWN).collect();
        let settings = Settings::load(&path, &known)?;
        let origin = settings.text("site.origin")?.to_owned();
        let host = origin.strip_prefix("https://").unwrap_or_default();
        let fits = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.:".contains(&b);
        if host.is_empty() || !host.bytes().all(fits) {
            let why = "`https://` and a host, as a browser writes them";
            return Err(ConfigFault::Invalid("site.origin", why).into());
        }
        Ok(Self {
            kind,
            common: Common::read(&settings, kind.edge)?,
            listen: settings.address("site.listen")?,
            certificate: settings.path("site.certificate")?,
            origin,
            pages: settings.path("site.pages")?,
            pictures: settings
                .text("site.pictures")
                .unwrap_or_default()
                .to_owned(),
        })
    }

    /// What it may reach.
    #[must_use]
    pub fn rules(&self) -> Rules {
        let folders = [&self.certificate, &self.pages];
        self.common.rules(&folders, &[self.listen])
    }

    /// Serves until it is told to stop.
    ///
    /// # Errors
    /// For a key, a page or an address that cannot be had.
    pub async fn serve(self) -> Result<(), StartFault> {
        let public = Arc::new(PublicFolder::new(self.certificate));
        if public.now().is_none() {
            return Err(StartFault::Keys("the public certificate"));
        }
        let pages = Pages::read(&self.pages, &self.pictures);
        let pages = pages.ok_or(StartFault::Keys("the pages"))?;
        let (health, grace) = (self.common.health, self.common.grace);
        let ground = self.common.ground(self.kind.owner)?;
        let (copy, sound) = (ground.copy, ground.sound);
        let site = Site {
            origin: self.origin,
            pages,
            channel: self.kind.channel,
            operations: operations(self.kind.edge),
            setup: ground.setup,
            copy: copy.clone(),
            onward: ground.onward,
            floods: floods()?,
            most: MOST,
        };
        let listener = bound(self.listen, "the address").await?;
        let own = bound(health, "the address of its health").await?;
        let bounds = Bounds {
            connections: 4_096,
            per_address: 64,
            per_minute: 3_000,
            time: Duration::from_secs(30),
        };
        let stop = Stop::default();
        let certificate: Arc<dyn PublicCertificate> = public;
        let time: Time = Arc::new(SystemClock);
        let served = serve(
            site,
            (certificate, time),
            bounds,
            listener,
            stop.told(),
            grace,
        );
        tokio::select! {
            () = health::serve(stop.health(&copy, sound), own) => Err(StartFault::Serve("its health")),
            () = ground.owner.follow(&copy) => Ok(()),
            () = stop.listen() => Ok(()),
            ended = served => ended.map_err(|_| StartFault::Serve("TLS")),
        }
    }
}
