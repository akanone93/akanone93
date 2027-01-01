// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the program is made of: its settings, its keys and the way to the part `connector`.

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use kit_contract::Module;
use kit_ids::{CellId, Random, SystemClock, SystemRandom};
use kit_request::{EdgePart, Home, Part};
use kit_sandbox::{Network, Rules};
use kit_wire::base64;
use kit_wire::call::{Place, Request, Steps, call};
use kit_wire::config::{ConfigFault, Settings};
use kit_wire::health::{self, Health};
use kit_wire::public::{Bounds, PublicCertificate, Reply, serve};
use kit_wire::run::{Program, StartFault, stop_signal};
use kit_wire::sound::{Sound, looks};
use kit_wire::tls::{CertificateSource, FolderSource, PublicFolder, Time};
use serde_json::Value;
use tokio::net::TcpListener;

use crate::paths::Paths;
use crate::take::{Handed, Onward, Originals, Taker};

const KNOWN: [&str; 10] = [
    "cell.id",
    "cell.environment",
    "server.listen",
    "server.health",
    "server.shutdownGrace",
    "server.clockTolerance",
    "certificates.folder",
    "public.folder",
    "keys.folder",
    "connector.address",
];
/// The longest wait for the part `connector`, which lets the owner of a payment decide.
const ANSWER: Duration = Duration::from_secs(20);

/// The program.
pub(crate) struct Callback {
    home: Home,
    listen: SocketAddr,
    health: SocketAddr,
    tolerance: Duration,
    connector: SocketAddr,
    grace: Duration,
    certificates: PathBuf,
    public: PathBuf,
    keys: PathBuf,
}

/// The way to the part `connector`.
struct ToConnector {
    source: Arc<dyn CertificateSource>,
    home: Home,
    address: SocketAddr,
    time: Time,
}

fn reply(body: &[u8]) -> Option<Reply> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let status = value.get("status")?.as_u64()?;
    let text = |value: &Value, name: &str| Some(value.get(name)?.as_str()?.to_owned());
    let list = |name: &str| {
        value
            .get(name)
            .and_then(Value::as_array)
            .map_or(&[][..], |l| l)
    };
    let headers = list("headers").iter();
    let headers = headers.map(|one| Some((text(one, "name")?, text(one, "value")?)));
    let mut content = Vec::new();
    for part in list("body_parts") {
        content.extend(base64::read(part.as_str()?)?);
    }
    Some(Reply {
        status: u16::try_from(status).ok()?,
        headers: headers.collect::<Option<_>>()?,
        body: content,
    })
}

/// A new key of a request, as the interface writes one.
fn key(random: &dyn Random) -> String {
    let mut once = [0; 16];
    random.fill(&mut once);
    let mut key = String::new();
    for (place, byte) in once.iter().enumerate() {
        if matches!(place, 4 | 6 | 8 | 10) {
            key.push('-');
        }
        let _written = write!(key, "{byte:02x}");
    }
    key
}

impl Onward for ToConnector {
    async fn hand(&self, handed: Handed) -> Option<Reply> {
        let place = Place {
            part: Part::home(Module::Connectors)?,
            address: self.address,
            service: "wallet.v1.ConnectorService",
        };
        let body = handed.request.to_string();
        // One key for one arrival: the part itself knows a message that its sender repeats.
        let key = key(&SystemRandom);
        let request = Request {
            operation: "ReceiveCallback",
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time: ANSWER,
            headers: &[("wallet-key", key.as_str())],
        };
        let (source, time) = (self.source.clone(), self.time.clone());
        // Whether a message that got no answer was stored is not known: the sender repeats it,
        // and the part knows it again.
        let answer = call(source, self.home, place, request, time, Steps(&|_| {})).await;
        let answer = answer.ok().filter(|answer| answer.status == 200)?;
        reply(&answer.body)
    }
}

/// The collector of the watch has no interface yet, so no original can be kept: every message is
/// refused with 503, and its sender repeats it.
struct NoCollector;

impl Originals for NoCollector {
    fn keep(&self, _: &str, _: Vec<u8>) -> impl Future<Output = bool> + Send {
        core::future::ready(false)
    }
}

impl Program for Callback {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let settings = Settings::load(&path, &KNOWN)?;
        let invalid = ConfigFault::Invalid;
        let cell = CellId::parse(settings.text("cell.id")?);
        let env = match settings.text("cell.environment")? {
            "test" => proofs::Env::Test,
            "live" => proofs::Env::Live,
            _ => return Err(invalid("cell.environment", "`test` or `live`").into()),
        };
        Ok(Self {
            home: Home {
                cell: cell.map_err(|_| invalid("cell.id", "the ID of a cell"))?,
                env,
                part: Part::Edge(EdgePart::Callback),
            },
            listen: settings.address("server.listen")?,
            health: settings.local_address("server.health")?,
            tolerance: settings.clock_tolerance()?,
            connector: settings.address("connector.address")?,
            grace: settings.seconds("server.shutdownGrace", 30, 5..=300)?,
            certificates: settings.path("certificates.folder")?,
            public: settings.path("public.folder")?,
            keys: settings.path("keys.folder")?,
        })
    }

    fn rules(&self) -> Rules {
        Rules {
            read: vec![
                self.certificates.clone(),
                self.public.clone(),
                self.keys.clone(),
            ],
            network: Some(Network {
                listen: vec![self.listen.port(), self.health.port()],
                connect: vec![self.connector.port()],
            }),
            bounds: None,
        }
    }

    async fn serve(self) -> Result<(), StartFault> {
        let source = Arc::new(FolderSource::new(self.certificates.clone()));
        if source.own().is_none() || source.authority().is_none() {
            return Err(StartFault::Keys("the certificate"));
        }
        let public = Arc::new(PublicFolder::new(self.public.clone()));
        if public.now().is_none() {
            return Err(StartFault::Keys("the public certificate"));
        }
        let paths = std::fs::read_to_string(self.keys.join("callbacks")).ok();
        let paths = paths.and_then(|text| Paths::read(&text));
        let paths = paths.ok_or(StartFault::Keys("the list of callback addresses"))?;
        let watch = std::fs::read_to_string(self.keys.join("watch-originals")).ok();
        let watch = watch.and_then(|text| crate::paths::key(text.trim()));
        let watch = watch.ok_or(StartFault::Keys("the key of the watch for originals"))?;
        let time: Time = Arc::new(SystemClock);
        let sound = Sound::new(time.clone(), source.clone(), self.tolerance);
        let taker = Taker {
            paths: Arc::new(paths),
            watch,
            onward: ToConnector {
                source,
                home: self.home,
                address: self.connector,
                time: time.clone(),
            },
            originals: NoCollector,
        };
        let listener = TcpListener::bind(self.listen).await;
        let listener = listener.map_err(|_| StartFault::Serve("the address"))?;
        let own = TcpListener::bind(self.health).await;
        let own = own.map_err(|_| StartFault::Serve("the address of its health"))?;
        let stopping = Arc::new(AtomicBool::new(false));
        let told = stopping.clone();
        let stop = async move {
            stop_signal().await;
            told.store(true, Ordering::SeqCst);
        };
        let health = Health {
            dependencies: looks(sound).into(),
            stopping,
        };
        let bounds = Bounds {
            connections: 1_024,
            per_address: 64,
            per_minute: 3_000,
            time: Duration::from_secs(30),
        };
        let served = serve(taker, (public, time), bounds, listener, stop, self.grace);
        tokio::select! {
            () = health::serve(Arc::new(health), own) => Err(StartFault::Serve("its health")),
            ended = served => ended.map_err(|_| StartFault::Serve("TLS")),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    #[test]
    fn only_a_whole_answer_of_the_part_reaches_the_sender() {
        let body = br#"{"status":401,"headers":[{"name":"x-a","value":"b"}],"body_parts":["Zm8=","Zg=="]}"#;
        let whole = reply(body).unwrap();
        assert_eq!((whole.status, whole.body.as_slice()), (401, &b"fof"[..]));
        assert_eq!(whole.headers, [("x-a".to_owned(), "b".to_owned())]);
        assert_eq!(reply(br#"{"status":200}"#).unwrap(), Reply::plain(200));
        for wrong in [
            &b"{}"[..],
            b"",
            br#"{"status":70000}"#,
            br#"{"status":200,"headers":[{"name":"a"}]}"#,
            br#"{"status":200,"body_parts":["Zg"]}"#,
            br#"{"status":200,"body_parts":["Zh=="]}"#,
            br#"{"status":200,"body_parts":["Z g="]}"#,
        ] {
            assert_eq!(reply(wrong), None, "{}", String::from_utf8_lossy(wrong));
        }
    }
}
