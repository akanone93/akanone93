// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A connector program as it runs: the real process, asked as the part `connector` asks it, with
//! a gate of the test behind it that speaks `GateService` and holds the external system. Each
//! connector includes this file.

#![allow(dead_code)]

#[path = "../../../program/tests/all/authority.rs"]
mod authority;

use std::io::Write as _;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use authority::{Authority, NOW};
use aws_lc_rs::digest::{SHA256, digest};
use bytes::Bytes;
use kit_ids::{CellId, Clock as _, Instant, SystemClock};
use kit_partner::server::{Answer, Door, Take, serve};
use kit_request::{Home, Part};
use kit_wire::base64;
use kit_wire::call::{CallFault, Place, Request, Steps, call};
use kit_wire::tls::FolderSource;
use proofs::Env;
use serde_json::{Value, json};

const CELL: &str = "cel_01m8qedc00e008000000000001";

pub fn home(part: &'static str) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part: Part::Shared(part),
    }
}

/// What the external system answers to a message of an operation: status and body, or what the
/// gate says in its place.
pub type Outside = Box<dyn Fn(&str, &[u8]) -> Result<(u16, Vec<u8>), Value> + Send + Sync>;

pub struct Gate {
    outside: Outside,
    /// What it says of itself.
    pub state: Mutex<Value>,
    /// Every request as the program sent it.
    heard: Mutex<Vec<Value>>,
    slow: AtomicU32,
}

impl Gate {
    fn said(&self, path: &str, request: &Value) -> Value {
        if path.ends_with("/GetState") {
            return json!({"state": *self.state.lock().unwrap()});
        }
        self.heard.lock().unwrap().push(request.clone());
        let body = base64::read(request["body"].as_str().unwrap()).unwrap();
        match (self.outside)(request["operation"].as_str().unwrap(), &body) {
            Ok((status, body)) => json!({"written": true,
                "answer": {"status": status, "body": base64::write(&body)}}),
            Err(said) => said,
        }
    }
}

impl Gate {
    /// A gate with the certificates of this folder that takes calls of `caller` only.
    pub async fn open(
        folder: PathBuf,
        names: [&'static str; 2],
        outside: Outside,
    ) -> (Arc<Self>, SocketAddr) {
        let gate = Arc::new(Self {
            outside,
            state: Mutex::new(json!({"registrationDigest": "", "version": "1.0.0",
                "connectionsOpen": 1, "connectionsExpected": 1, "credentials": []})),
            heard: Mutex::default(),
            slow: AtomicU32::new(0),
        });
        let [own, caller] = names;
        let door = Door {
            source: Arc::new(FolderSource::new(folder)),
            caller: home(own).identity(Part::Shared(caller)),
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(tokio::spawn(serve(door, gate.clone(), listener)));
        (gate, address)
    }

    /// What it was asked to send since the last time.
    pub fn heard(&self) -> Vec<Value> {
        std::mem::take(&mut self.heard.lock().unwrap())
    }
}

impl Take for Gate {
    fn take(self: Arc<Self>, path: String, body: Bytes) -> Answer {
        Box::pin(async move {
            let request: Value = serde_json::from_slice(&body).unwrap();
            if path.ends_with("/Exchange") {
                let slow = self.slow.load(Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(slow.into())).await;
            }
            Some((200, self.said(&path, &request).to_string().into_bytes()))
        })
    }
}

pub struct Rig {
    child: Child,
    folder: PathBuf,
    program: SocketAddr,
    part: &'static str,
    gate: Arc<Gate>,
    pub build: String,
}

impl Drop for Rig {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
        drop(std::fs::remove_dir_all(&self.folder));
    }
}

fn free() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap()
}

/// The certificate folder of a program.
fn certified(authority: &Authority, at: &Path, name: &'static str) -> Arc<FolderSource> {
    let own = authority.issue(&[&home(name).identity(Part::Shared(name))], NOW);
    Arc::new(FolderSource::new(authority.folder(&at.join(name), &own)))
}

impl Rig {
    /// Starts `binary` as the connector `a` in `folder`, with this system outside. `names` are
    /// the names of the program and of its gate.
    pub async fn start(binary: &str, name: &str, outside: Outside) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        drop(std::fs::remove_dir_all(&folder));
        std::fs::create_dir_all(&folder).unwrap();
        let authority = Authority::new();
        for part in ["connector", "connector-a", "gate-a", "service-x"] {
            certified(&authority, &folder, part);
        }
        let program = free();
        let names = ["gate-a", "connector-a"];
        let (gate, address) = Gate::open(folder.join("gate-a"), names, outside).await;
        let settings = format!(
            "cell.id = {CELL}\ncell.environment = test\nconnector.id = a\n\
             server.listen = {program}\ngate.address = {address}\n\
             certificates.folder = {}\n",
            folder.join("connector-a").display()
        );
        let mut file = std::fs::File::create(folder.join("conf")).unwrap();
        file.write_all(settings.as_bytes()).unwrap();
        let child = Command::new(binary)
            .arg(folder.join("conf"))
            .env_clear()
            .stderr(std::fs::File::create(folder.join("log")).unwrap())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let build = digest(&SHA256, &std::fs::read(binary).unwrap());
        let build = build.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        let rig = Self {
            child,
            folder,
            program,
            part: "connector",
            gate,
            build,
        };
        for _ in 0..200 {
            if rig.common("Describe", &json!({})).await.is_ok() {
                return rig;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "not ready: {}",
            std::fs::read_to_string(rig.folder.join("log")).unwrap()
        );
    }

    /// As another program of the cell.
    pub fn calling_as(&mut self, part: &'static str) {
        self.part = part;
    }

    /// How long the external system takes, in milliseconds.
    pub fn slow(&self, ms: u32) {
        self.gate.slow.store(ms, Ordering::SeqCst);
    }

    /// What the gate was asked to send since the last time.
    pub fn heard(&self) -> Vec<Value> {
        self.gate.heard()
    }

    pub async fn ask(&self, at: (&str, &str), body: &Value) -> Result<Value, CallFault> {
        let place = Place {
            part: Part::Shared("connector-a"),
            address: self.program,
            service: at.0,
        };
        let body = body.to_string();
        let request = Request {
            operation: at.1,
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time: Duration::from_secs(10),
            headers: &[],
        };
        let source = Arc::new(FolderSource::new(self.folder.join(self.part)));
        let time = Arc::new(SystemClock);
        let answer = call(
            source,
            home(self.part),
            place,
            request,
            time,
            Steps(&|_| {}),
        )
        .await?;
        assert_eq!(answer.status, 200, "{at:?}");
        Ok(serde_json::from_slice(&answer.body).unwrap())
    }

    pub async fn common(&self, operation: &str, body: &Value) -> Result<Value, CallFault> {
        let at = ("connector.v1.ConnectorService", operation);
        self.ask(at, body).await
    }

    /// Hands over the configuration `c1` with these settings; true once it is in use.
    pub async fn configure(&self, settings: &Value) -> bool {
        let document = json!({"connector_id": "a", "build_id": self.build, "settings": settings});
        let body = json!({"configVersion": "c1", "document": document.to_string()});
        let answer = self.common("Configure", &body).await.unwrap();
        answer["state"] == "CONFIGURE_STATE_READY"
    }
}

/// The envelope of a request with this key.
pub fn context(key: &str) -> Value {
    json!({"cell": CELL, "env": "ENV_TEST", "connectorId": "a", "configVersion": "c1",
        "requestKey": key, "requestNumber": "7", "attempt": 1, "deadline": ahead(5_000),
        "purpose": "test"})
}

/// An instant so many milliseconds from now.
pub fn ahead(ms: i64) -> String {
    let now = SystemClock.now().unix_millis();
    Instant::from_unix_millis(now + ms).unwrap().to_string()
}
