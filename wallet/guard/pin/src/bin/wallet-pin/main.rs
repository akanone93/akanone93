// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-pin <settings>`: the PIN service as a program of its own (`ARC-093`). It signs in to
//! its database as `wallet_pin`, admits `identity` alone and tells the guard of every new PIN.

mod keys;
mod wire;

use std::io::Write as _;
use std::net::SocketAddr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use proofs::{Algorithm, CellId, Env, Instant, Text, Tolerance, Word as _};
use tokio::net::TcpListener;
use tokio::task::JoinSet;
use tokio_postgres::NoTls;
use wallet_door::json::{Fields, Value, base64};
use wallet_door::{Door, Fault, Files, Limits, Settings};
use wallet_pin::{
    EnvelopeKey, Guard, Machine, NotConfirmed, Part, PartKey, PinReport, PinService, Setup,
    WebPlace, WebPlaces,
};

const USER: &str = "wallet_pin";
/// Who may call: the module `identity`, for every operation (`pin.proto`).
const CALLERS: &[&str] = &["identity"];
const TABLE: &[(&str, &[&str])] = &[
    ("GetNumber", CALLERS),
    ("CheckPin", CALLERS),
    ("SetPin", CALLERS),
    ("OpenRecovery", CALLERS),
    ("StopRecovery", CALLERS),
    ("ExpectPerson", CALLERS),
    ("ApplyEntries", CALLERS),
    ("GetState", CALLERS),
    ("EndPin", CALLERS),
    ("EndPhone", CALLERS),
];

/// The guard behind its door.
struct RemoteGuard {
    files: Files,
    address: SocketAddr,
    identity: String,
}

impl Guard for RemoteGuard {
    async fn report_pin_set(&self, report: &PinReport) -> Result<(), NotConfirmed> {
        let body = Value::object([
            ("party_id", Value::text(report.party.write())),
            ("set_at", Value::text(report.set_at.write())),
            ("pin_way", Value::text(report.way.write())),
        ]);
        let to = (self.address, self.identity.clone());
        let path = "/wallet.v1.GuardService/ReportPinSet";
        let time = Duration::from_secs(5);
        match wallet_door::post(&self.files, to, (path, None), body.write(), time).await {
            Some((200, _)) => Ok(()),
            _ => Err(NotConfirmed),
        }
    }
}

type Service = PinService<keys::Keys, RemoteGuard, Machine>;

struct Program {
    service: Arc<Service>,
    pool: deadpool_postgres::Pool,
    home: String,
}

impl Door for Program {
    fn service(&self) -> &'static str {
        "/wallet.v1.PinService/"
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
        _: &str,
        key: Option<&str>,
        request: Fields,
    ) -> Result<Value, Fault> {
        wire::call(&self.service, operation, key, request).await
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

/// `<kid> <method> <public key in Base64>`, one line for each key.
fn part(settings: &mut Settings, name: &str, identity: &str) -> Result<Part, String> {
    let line = |line: String| {
        let mut words = line.split(' ');
        let kid = Text::read(words.next()?).ok()?;
        let alg = Algorithm::read(words.next()?).ok()?;
        let public = base64(words.next()?)?;
        words
            .next()
            .is_none()
            .then_some(PartKey { kid, alg, public })
    };
    let keys = settings.all(name).into_iter().map(line);
    let keys: Option<Vec<_>> = keys.collect();
    let keys = keys.filter(|keys| !keys.is_empty());
    Ok(Part {
        name: Text::read(identity).map_err(|_| "identity")?,
        keys: keys.ok_or_else(|| format!("settings: {name} is invalid"))?,
    })
}

/// `<kid> <file of the private key> <from> <until> <file of the signed public key>`.
fn envelope(settings: &Settings, line: &str, keys: &mut keys::Keys) -> Option<EnvelopeKey> {
    let words: Vec<&str> = line.split(' ').collect();
    let [kid, file, from, until, document] = words.as_slice() else {
        return None;
    };
    let kid = Text::read(kid).ok()?;
    let public = keys.add_envelope(&kid, &settings.path(file))?;
    Some(EnvelopeKey {
        public,
        document: std::fs::read(settings.path(document)).ok()?,
        from: Instant::read(from).ok()?,
        until: Instant::read(until).ok()?,
        kid,
    })
}

/// The keys of this service: the envelope keys, the verifier keys (the last line is the newest)
/// and the key for PIN proofs.
fn secrets(settings: &mut Settings) -> Result<(keys::Keys, Vec<EnvelopeKey>, Text, Text), String> {
    let mut keys = keys::Keys::default();
    let mut envelopes = Vec::new();
    for line in settings.all("envelope_key") {
        let key = envelope(settings, &line, &mut keys).ok_or("settings: envelope_key")?;
        envelopes.push(key);
    }
    let mut verifier = None;
    for line in settings.all("verifier_key") {
        let named = line.split_once(' ').and_then(|(kid, file)| {
            let kid = Text::read(kid).ok()?;
            keys.add_verifier(&kid, &settings.path(file))?;
            Some(kid)
        });
        verifier = Some(named.ok_or("settings: verifier_key")?);
    }
    let line = settings.one("proof_key")?;
    let proof = line.split_once(' ').and_then(|(kid, file)| {
        let kid = Text::read(kid).ok()?;
        keys.set_proof(&kid, &settings.path(file))?;
        Some(kid)
    });
    let proof = proof.ok_or("settings: proof_key")?;
    let verifier = verifier.ok_or("settings: verifier_key is missing")?;
    Ok((keys, envelopes, verifier, proof))
}

fn place(settings: &mut Settings, name: &str) -> Result<WebPlace, String> {
    settings.parsed(name, |line| {
        let (origin, rp_id) = line.split_once(' ')?;
        Some(WebPlace {
            origin: origin.to_owned(),
            rp_id: rp_id.to_owned(),
        })
    })
}

/// The pool of the own user. The connection is not sealed, so the database is on this machine.
fn database(settings: &mut Settings) -> Result<deadpool_postgres::Pool, String> {
    let config = settings.parsed("database", |value| {
        let config: tokio_postgres::Config = value.parse().ok()?;
        let near = |host: &tokio_postgres::config::Host| match host {
            tokio_postgres::config::Host::Tcp(name) => name == "127.0.0.1" || name == "::1",
            tokio_postgres::config::Host::Unix(_) => true,
        };
        let own = config.get_user() == Some(USER) && config.get_hosts().iter().all(near);
        (own && config.get_hostaddrs().is_empty()).then_some(config)
    })?;
    wallet_pin::pool(config, NoTls, 16).map_err(|_| "database pool".to_owned())
}

async fn run(path: &Path) -> Result<(), String> {
    let mut settings = Settings::read(path)?;
    let cell: CellId = word(&mut settings, "cell")?;
    let env: Env = word(&mut settings, "env")?;
    let home = format!("spiffe://{}.{}/", cell.write(), env.write());
    let identity = |part: &str| format!("{home}{part}");
    let tls = settings.one("tls")?;
    let files = Files::new(settings.path(&tls))?;
    let listen: SocketAddr = settings.parsed("listen", |v| v.parse().ok())?;
    let health: SocketAddr = settings.parsed("health", |v| v.parse().ok())?;
    let guard = RemoteGuard {
        files: files.clone(),
        address: settings.parsed("guard", |v| v.parse().ok())?,
        identity: identity("guard"),
    };
    let pool = database(&mut settings)?;
    let (keys, envelope_keys, verifier_key, proof_key) = secrets(&mut settings)?;
    let text = |value: String| Text::read(&value).map_err(|_| "identity".to_owned());
    let mut readers = Vec::new();
    for reader in settings.all("reader") {
        readers.push(text(reader)?);
    }
    let setup = Setup {
        cell,
        env,
        name: text(identity("pin"))?,
        readers,
        envelope_keys,
        verifier_key,
        proof_key,
        gateway: part(&mut settings, "gateway_key", &identity("ussd"))?,
        watch: part(&mut settings, "watch_key", &identity("watch"))?,
        custodians: part(&mut settings, "custodian_key", "key-ceremony")?,
        places: WebPlaces {
            portal: place(&mut settings, "portal")?,
            console: place(&mut settings, "console")?,
        },
        tolerance: Tolerance::default(),
        comparisons: settings.parsed("comparisons", |v| v.parse().ok())?,
    };
    settings.done()?;
    let service = PinService::new(pool.clone(), keys, guard, Machine, setup);
    let service = Arc::new(service.map_err(|_| "keys of other parts cannot be used")?);
    let listener = TcpListener::bind(listen).await.map_err(|_| "listen")?;
    let local = TcpListener::bind(health).await.map_err(|_| "health")?;
    let mut beside = JoinSet::new();
    beside.spawn(rounds(service.clone()));
    let program = Arc::new(Program {
        service,
        pool,
        home,
    });
    let stop = wallet_door::stop_signal();
    let served = wallet_door::serve(program, files, listener, local, Limits::default(), stop).await;
    beside.shutdown().await;
    served
}

/// Reports to the guard until it confirms them, and removes what is old.
async fn rounds(service: Arc<Service>) {
    for round in (0_u64..720).cycle() {
        // A round that fails is done again by the next one.
        let _ = service.send_reports().await;
        if round == 0 {
            let _ = service.clean().await;
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let done = match (arguments.next(), arguments.next()) {
        (Some(path), None) => run(Path::new(&path)).await,
        _ => Err("usage: wallet-pin <settings>".to_owned()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(fault) => {
            drop(writeln!(std::io::stderr(), "wallet-pin: {fault}"));
            ExitCode::FAILURE
        }
    }
}
