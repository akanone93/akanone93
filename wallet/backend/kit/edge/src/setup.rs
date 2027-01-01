// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings and keys that every program of the edge with persons before it has.

use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use aws_lc_rs::hmac;
use kit_contract::Module;
use kit_ids::{CellId, Clock as _, SystemClock};
use kit_request::{
    EdgePart, Floods, Followed, Home, ListKeys, ListOwner, Part, RequestLimits, Setup,
};
use kit_sandbox::{Network, Rules};
use kit_wire::call::Place;
use kit_wire::config::{ConfigFault, Settings};
use kit_wire::health::{Health, Probe};
use kit_wire::run::{StartFault, stop_signal};
use kit_wire::sound::{Sound, looks};
use kit_wire::tls::{CertificateSource, FolderSource};
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::follow::Owner;
use crate::onward::Onward;
use crate::routes::Routes;

/// The names of these settings.
pub const COMMON: [&str; 8] = [
    "cell.id",
    "cell.environment",
    "server.health",
    "server.shutdownGrace",
    "server.clockTolerance",
    "certificates.folder",
    "keys.folder",
    "programs.addresses",
];

/// The bytes of a text of hexadecimal digits with exactly `size` bytes.
#[must_use]
pub fn hex(text: &str, size: usize) -> Option<Vec<u8>> {
    let digits = text.bytes().all(|b| b.is_ascii_hexdigit());
    (digits && Some(text.len()) == size.checked_mul(2)).then_some(())?;
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// A listener on this address.
///
/// # Errors
/// `Serve` with `what` if the address cannot be had.
pub async fn bound(at: SocketAddr, what: &'static str) -> Result<TcpListener, StartFault> {
    let listener = TcpListener::bind(at).await;
    listener.map_err(|_| StartFault::Serve(what))
}

/// The limits of the delivered settings, for the only instance.
///
/// # Errors
/// `Serve` if they do not fit together.
pub fn floods() -> Result<Floods, StartFault> {
    let floods = Floods::new(RequestLimits::default(), 100, NonZeroU32::MIN, None);
    floods.ok_or(StartFault::Serve("its limits"))
}

/// What the settings say.
pub struct Common {
    /// This program.
    pub home: Home,
    /// Where its health is asked for.
    pub health: SocketAddr,
    /// How long what runs may take to end.
    pub grace: Duration,
    /// How far its clock may differ.
    pub tolerance: Duration,
    certificates: PathBuf,
    keys: PathBuf,
    routes: Routes,
}

/// What a program of the edge works with.
pub struct Ground {
    /// What checks tokens and passes.
    pub setup: Setup,
    /// What has ended.
    pub copy: Arc<Followed>,
    /// Who tells it.
    pub owner: Owner,
    /// The way to the parts.
    pub onward: Onward,
    /// The look of the program at its own clock and certificate.
    pub sound: Sound,
}

/// Ends the listeners of a program.
pub struct Stop {
    told: watch::Sender<bool>,
    stopping: Arc<AtomicBool>,
}

impl Default for Stop {
    fn default() -> Self {
        Self {
            told: watch::Sender::new(false),
            stopping: Arc::default(),
        }
    }
}

impl Stop {
    /// Ends when the program has to stop.
    pub fn told(&self) -> impl Future<Output = ()> + Send + use<> {
        let mut told = self.told.subscribe();
        async move { drop(told.wait_for(|stop| *stop).await) }
    }

    /// Waits for the signal to stop, tells it, and never ends.
    pub async fn listen(&self) {
        stop_signal().await;
        self.stopping.store(true, Ordering::SeqCst);
        self.told.send_replace(true);
        std::future::pending::<()>().await;
    }

    /// The health of a program that follows `copy` and looks at itself with `sound`.
    #[must_use]
    pub fn health(&self, copy: &Arc<Followed>, sound: Sound) -> Arc<Health> {
        let seen = copy.clone();
        let fresh: Probe = Box::new(move || {
            let fresh = seen.is_fresh(SystemClock.now());
            Box::pin(std::future::ready(fresh))
        });
        Arc::new(Health {
            dependencies: [("lists", fresh)].into_iter().chain(looks(sound)).collect(),
            stopping: self.stopping.clone(),
        })
    }
}

impl Common {
    /// Reads them.
    ///
    /// # Errors
    /// For a setting that is missing or not allowed.
    pub fn read(settings: &Settings, edge: EdgePart) -> Result<Self, ConfigFault> {
        let invalid = ConfigFault::Invalid;
        let cell = CellId::parse(settings.text("cell.id")?);
        let env = match settings.text("cell.environment")? {
            "test" => proofs::Env::Test,
            "live" => proofs::Env::Live,
            _ => return Err(invalid("cell.environment", "`test` or `live`")),
        };
        let (name, text) = ("programs.addresses", settings.text("programs.addresses")?);
        Ok(Self {
            home: Home {
                cell: cell.map_err(|_| invalid("cell.id", "the ID of a cell"))?,
                env,
                part: Part::Edge(edge),
            },
            health: settings.local_address("server.health")?,
            grace: settings.seconds("server.shutdownGrace", 30, 5..=300)?,
            tolerance: settings.clock_tolerance()?,
            certificates: settings.path("certificates.folder")?,
            keys: settings.path("keys.folder")?,
            routes: Routes::read(edge, name, text)?,
        })
    }

    /// What the program may reach, with these own folders and addresses beside the common ones.
    #[must_use]
    pub fn rules(&self, folders: &[&PathBuf], listen: &[SocketAddr]) -> Rules {
        let own = folders.iter().map(|folder| (*folder).clone());
        let listen = listen.iter().chain([&self.health]);
        Rules {
            read: own
                .chain([self.certificates.clone(), self.keys.clone()])
                .collect(),
            network: Some(Network {
                listen: listen.map(SocketAddr::port).collect(),
                connect: self.routes.ports().collect(),
            }),
            bounds: None,
        }
    }

    /// The lines `<owner> <name> <hex>` of one owner in a file of the folder of keys.
    fn lines(&self, file: &str, owner: ListOwner) -> Option<Vec<(String, Vec<u8>)>> {
        let text = std::fs::read_to_string(self.keys.join(file)).ok()?;
        let start = format!("{} ", owner.name());
        let lines = text.lines().filter_map(|line| line.strip_prefix(&start));
        lines
            .map(|line| {
                let (name, public) = line.rsplit_once(' ').unwrap_or(("", line));
                Some((name.to_owned(), hex(public, 65)?))
            })
            .collect()
    }

    /// Reads the keys and certificates. `owner` is who signs the sessions of this edge.
    ///
    /// # Errors
    /// For a key or certificate that is missing or cannot be read whole.
    pub fn ground(self, owner: ListOwner) -> Result<Ground, StartFault> {
        let source: Arc<dyn CertificateSource> =
            Arc::new(FolderSource::new(self.certificates.clone()));
        if source.own().is_none() || source.authority().is_none() {
            return Err(StartFault::Keys("the certificate"));
        }
        let unknown = || StartFault::Keys("the keys of tokens");
        let issuer = |module| {
            let part = Part::home(module).ok_or_else(unknown)?;
            Ok::<_, StartFault>(self.home.identity(part))
        };
        let setup = Setup {
            identity_issuer: issuer(Module::Identity)?,
            staff_issuer: issuer(Module::Staff)?,
            tolerance: self.tolerance,
            home: self.home,
        };
        let (module, service) = match owner {
            ListOwner::Identity => (Module::Identity, "wallet.v1.IdentityService"),
            ListOwner::Staff => (Module::Staff, "wallet.v1.StaffService"),
        };
        let part = Part::home(module).ok_or_else(unknown)?;
        let why = "the program that signs the sessions too";
        let address = self.routes.at(part);
        let address = address.ok_or(ConfigFault::Invalid("programs.addresses", why))?;
        let lists = self.lines("lists", owner).and_then(|mut all| all.pop());
        let (_, public) = lists.ok_or(StartFault::Keys("the key of the lists"))?;
        let mut keys = ListKeys::default();
        match owner {
            ListOwner::Identity => keys.identity = Some(public),
            ListOwner::Staff => keys.staff = Some(public),
        }
        let tokens = self.lines("tokens", owner).unwrap_or_default();
        let clock = Arc::new(SystemClock);
        let copy = Followed::new(setup.clone(), owner, keys, tokens, clock);
        let text = std::fs::read_to_string(self.keys.join("network")).ok();
        let network = text.and_then(|text| hex(text.trim(), 32));
        let network = network.ok_or(StartFault::Keys("the key for addresses of customers"))?;
        let clock = Arc::new(SystemClock);
        let sound = Sound::new(clock, source.clone(), self.tolerance);
        Ok(Ground {
            sound,
            setup,
            copy: Arc::new(copy.ok_or_else(unknown)?),
            owner: Owner {
                owner,
                place: Place {
                    part,
                    address,
                    service,
                },
                home: self.home,
                source: source.clone(),
            },
            onward: Onward {
                routes: self.routes,
                home: self.home,
                source,
                network: hmac::Key::new(hmac::HMAC_SHA256, &network),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_of_digits_is_read_whole_or_not_at_all() {
        assert_eq!(hex("00ffA1", 3), Some(vec![0, 255, 161]));
        for wrong in ["", "00", "00ff", "00ff0", "00ffzz", "00ff+1"] {
            assert_eq!(hex(wrong, 3), None, "{wrong}");
        }
    }
}
