// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-guard <settings>`: the guard as a program of its own (`ARC-093`, `GRD-042`). It signs
//! in to its database as `wallet_guard` and opens no other connection.

mod keys;
mod wire;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use deadpool_postgres::{Manager, Pool};
use proofs::{
    Algorithm, CellId, Connector, Env, Gate, Instant, Key, Keys, Kind, Owner, Text, Tolerance,
    Word as _,
};
use tokio::net::TcpListener;
use tokio::task::JoinSet;
use tokio_postgres::NoTls;
use wallet_door::json::{Fields, Value, base64};
use wallet_door::{Door, Fault, Files, Limits, Settings};
use wallet_guard::{Clock, Guard, Home, Mode, Origins, Part};

const USER: &str = "wallet_guard";
const ENGINE: &[&str] = &["engine"];
const IDENTITY: &[&str] = &["identity"];
const STAFF: &[&str] = &["staff"];
const WATCH: &[&str] = &["watch"];
const PIN: &[&str] = &["pin"];
const EITHER: &[&str] = &["engine", "staff"];
/// The callers of `modules/guard.md` §6 for the operations that are built.
const TABLE: &[(&str, &[&str])] = &[
    ("RequestPermit", ENGINE),
    ("GetPermit", ENGINE),
    ("RegisterKey", IDENTITY),
    ("EndKey", IDENTITY),
    ("ReportPinSet", PIN),
    ("ReportPhoneChange", IDENTITY),
    ("EndMandate", ENGINE),
    ("EndDestination", EITHER),
    ("ApplyStaffKeys", STAFF),
    ("ApplyReleases", STAFF),
    ("PutCover", WATCH),
    ("PutStop", WATCH),
    ("ProposePolicy", STAFF),
    ("SignPolicy", STAFF),
    ("ObjectPolicy", STAFF),
];

/// The clock of the machine.
struct Machine;

impl Clock for Machine {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place where this program reads the clock"
    )]
    fn now(&self) -> Instant {
        let passed = SystemTime::now().duration_since(UNIX_EPOCH).ok();
        let millis = passed.and_then(|passed| u64::try_from(passed.as_millis()).ok());
        // With a clock that gives nothing no decision is right: the program ends.
        millis
            .and_then(|millis| Instant::from_millis(millis).ok())
            .unwrap_or_else(|| std::process::abort())
    }
}

struct Program {
    guard: Arc<Guard<keys::Keys, Machine>>,
    pool: Pool,
    home: String,
}

impl Door for Program {
    fn service(&self) -> &'static str {
        "/wallet.v1.GuardService/"
    }

    fn table(&self) -> &'static [(&'static str, &'static [&'static str])] {
        TABLE
    }

    fn identity(&self, part: &str) -> String {
        format!("{}{part}", self.home)
    }

    async fn call(
        &self,
        operation: &'static str,
        caller: &str,
        _: Option<&str>,
        request: Fields,
    ) -> Result<Value, Fault> {
        wire::call(&self.guard, operation, caller, request).await
    }

    async fn ready(&self) -> bool {
        match self.pool.get().await {
            Ok(client) => client.simple_query("SELECT 1").await.is_ok(),
            Err(_) => false,
        }
    }
}

fn word<W: proofs::Word>(settings: &mut Settings, name: &str) -> Result<W, String> {
    settings.parsed(name, |value| W::read(value).ok())
}

/// The keys of another part.
struct Ring<'a> {
    cell: &'a CellId,
    env: Env,
}

impl Ring<'_> {
    /// `<kid> <method> <public key in Base64>` for statements of one type.
    fn key<T: Kind>(&self, identity: &str, words: &[&str]) -> Option<Key> {
        let [kid, alg, public] = words else {
            return None;
        };
        let kid = Text::read(kid).ok()?;
        let alg = Algorithm::read(alg).ok()?;
        let issuer = Text::read(identity).ok()?;
        let cell = self.cell.clone();
        Key::new::<T>(kid, alg, issuer, cell, self.env, &base64(public)?).ok()
    }

    fn lines<T: Kind>(
        &self,
        settings: &mut Settings,
        name: &str,
        identity: &str,
    ) -> Result<Vec<Key>, String> {
        let one = |line: &String| {
            let words: Vec<&str> = line.split(' ').collect();
            self.key::<T>(identity, &words)
        };
        let keys: Option<Vec<_>> = settings.all(name).iter().map(one).collect();
        keys.ok_or_else(|| format!("settings: {name} is invalid"))
    }

    /// `<name of the connector> <kid> <method> <public key>`.
    fn named<T: Kind>(
        &self,
        settings: &mut Settings,
        name: &str,
        identity: &str,
    ) -> Result<BTreeMap<String, Part>, String> {
        let mut found: BTreeMap<String, Vec<Key>> = BTreeMap::new();
        for line in settings.all(name) {
            let words: Vec<&str> = line.split(' ').collect();
            let split = words.split_first().and_then(|(connector, rest)| {
                let part = format!("{identity}{connector}");
                Some(((*connector).to_owned(), self.key::<T>(&part, rest)?))
            });
            let (connector, key) = split.ok_or_else(|| format!("settings: {name} is invalid"))?;
            found.entry(connector).or_default().push(key);
        }
        let part = |(connector, keys): (String, Vec<Key>)| {
            let identity = format!("{identity}{connector}");
            let keys = Keys::new(keys).map_err(|_| format!("settings: {name} is invalid"))?;
            Ok((connector, Part { identity, keys }))
        };
        found.into_iter().map(part).collect()
    }
}

fn part(identity: String, keys: Vec<Key>) -> Result<Part, String> {
    let keys = Keys::new(keys).map_err(|_| format!("keys of {identity} cannot be used"))?;
    Ok(Part { identity, keys })
}

fn needed(keys: Vec<Key>, name: &str) -> Result<Vec<Key>, String> {
    if keys.is_empty() {
        Err(format!("settings: {name} is missing"))
    } else {
        Ok(keys)
    }
}

fn home(settings: &mut Settings, own_key: Vec<u8>) -> Result<Home, String> {
    let cell: CellId = word(settings, "cell")?;
    let env: Env = word(settings, "env")?;
    let base = format!("spiffe://{}.{}/", cell.write(), env.write());
    let identity = |part: &str| format!("{base}{part}");
    let ring = Ring { cell: &cell, env };
    let engine = ring.lines::<proofs::Instruction>(settings, "engine_key", &identity("engine"))?;
    let engine = part(identity("engine"), needed(engine, "engine_key")?)?;
    let watched = identity("watch");
    let mut watch = ring.lines::<proofs::Cover>(settings, "cover_key", &watched)?;
    watch.extend(ring.lines::<proofs::Stop>(settings, "stop_key", &watched)?);
    let watch = part(watched, needed(watch, "cover_key")?)?;
    let pin = ring.lines::<proofs::PinProof>(settings, "pin_key", &identity("pin"))?;
    let pin = part(identity("pin"), needed(pin, "pin_key")?)?;
    let custodians = "key-ceremony";
    let keys = ring.lines::<proofs::StaffKeys>(settings, "custodian_key", custodians)?;
    let custodians = part(custodians.to_owned(), needed(keys, "custodian_key")?)?;
    let connectors = ring.named::<Connector>(settings, "connector_key", &identity("connector-"))?;
    let gates = ring.named::<Gate>(settings, "gate_key", &identity("gate-"))?;
    let refusing = settings.all("refusing_status").into_iter().map(|line| {
        let (connector, value) = line.split_once(' ').ok_or("settings: refusing_status")?;
        Ok::<_, &str>((connector.to_owned(), value.to_owned()))
    });
    let refusing_status = refusing.collect::<Result<BTreeSet<_>, _>>()?;
    let mode = settings.parsed("mode", |value| match value {
        "native" => Some(Mode::Native),
        "connected" => Some(Mode::Connected),
        _ => None,
    })?;
    Ok(Home {
        institution: word::<Owner>(settings, "institution")?,
        identity: identity("guard"),
        own_key,
        engine,
        watch,
        pin,
        identity_part: identity("identity"),
        // `parties` may not call the guard: no name stands here.
        parties_part: String::new(),
        staff_part: identity("staff"),
        custodians,
        connectors,
        gates,
        refusing_status,
        tolerance: Tolerance::default(),
        day_begins: settings.parsed("day_begins_ms", |v| v.parse().ok())?,
        origins: Origins {
            portal: settings.one("portal")?,
            console: settings.one("console")?,
            relying_party: settings.one("relying_party")?,
        },
        cell,
        env,
        mode,
    })
}

/// The pool of the own user. The connection is not sealed, so the database is on this machine.
fn database(settings: &mut Settings) -> Result<Pool, String> {
    let config = settings.parsed("database", |value| {
        let config: tokio_postgres::Config = value.parse().ok()?;
        let near = |host: &tokio_postgres::config::Host| match host {
            tokio_postgres::config::Host::Tcp(name) => name == "127.0.0.1" || name == "::1",
            tokio_postgres::config::Host::Unix(_) => true,
        };
        let own = config.get_user() == Some(USER) && config.get_hosts().iter().all(near);
        (own && config.get_hostaddrs().is_empty()).then_some(config)
    })?;
    let pool = Pool::builder(Manager::new(config, NoTls)).max_size(16);
    pool.build().map_err(|_| "database pool".to_owned())
}

async fn run(path: &Path) -> Result<(), String> {
    let mut settings = Settings::read(path)?;
    let tls = settings.one("tls")?;
    let files = Files::new(settings.path(&tls))?;
    let listen: SocketAddr = settings.parsed("listen", |v| v.parse().ok())?;
    let health: SocketAddr = settings.parsed("health", |v| v.parse().ok())?;
    let pool = database(&mut settings)?;
    let keys = keys::Keys::read(&mut settings)?;
    let home = home(&mut settings, keys.public())?;
    let base = format!("spiffe://{}.{}/", home.cell.write(), home.env.write());
    settings.done()?;
    let guard = Arc::new(Guard::new(pool.clone(), home, keys, Machine));
    let listener = TcpListener::bind(listen).await.map_err(|_| "listen")?;
    let local = TcpListener::bind(health).await.map_err(|_| "health")?;
    let mut beside = JoinSet::new();
    beside.spawn(registers(guard.clone()));
    let program = Arc::new(Program {
        guard,
        pool,
        home: base,
    });
    let stop = wallet_door::stop_signal();
    let served = wallet_door::serve(program, files, listener, local, Limits::default(), stop).await;
    beside.shutdown().await;
    served
}

/// Compares the registers with their proofs again and again; what differs raises its alarm
/// inside the guard.
async fn registers(guard: Arc<Guard<keys::Keys, Machine>>) {
    loop {
        if let Err(error) = guard.check_registers().await {
            let line = format!("wallet-guard: {}", error.reason());
            drop(writeln!(std::io::stderr(), "{line}"));
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let done = match (arguments.next(), arguments.next()) {
        (Some(path), None) => run(Path::new(&path)).await,
        _ => Err("usage: wallet-guard <settings>".to_owned()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(fault) => {
            drop(writeln!(std::io::stderr(), "wallet-guard: {fault}"));
            ExitCode::FAILURE
        }
    }
}
