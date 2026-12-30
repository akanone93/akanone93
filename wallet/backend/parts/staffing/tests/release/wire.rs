// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The wire of the test: keys, programs, calls of the portal, passes and the sign-in.

static COUNTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, EcdsaSigningAlgorithm, KeyPair as _,
};
use kit_flow::Boundaries;
use kit_ids::SystemClock;
use kit_program::client::{self, Answer, Request, Target};
use kit_program::tls::FolderSource;
use kit_request::{EdgePart, Part, signed_bytes};
use proofs::{Hash, Word as _};
use serde_json::{Value, json};

use super::{CELL, CREDENTIAL, PORTAL, RELYING, STAFF_SERVICE, base64, from_base64, home, url};
use crate::authority::{Authority, NOW};

pub(crate) struct Signer {
    pub(crate) pair: EcdsaKeyPair,
    pub(crate) document: Vec<u8>,
}

impl Signer {
    pub(crate) fn with(algorithm: &'static EcdsaSigningAlgorithm) -> Self {
        let document = EcdsaKeyPair::generate_pkcs8(algorithm, &SystemRandom::new()).unwrap();
        let document = document.as_ref().to_vec();
        let pair = EcdsaKeyPair::from_pkcs8(algorithm, &document).unwrap();
        Self { pair, document }
    }

    pub(crate) fn new() -> Self {
        Self::with(&ECDSA_P256_SHA256_FIXED_SIGNING)
    }

    pub(crate) fn public(&self) -> Vec<u8> {
        self.pair.public_key().as_ref().to_vec()
    }

    pub(crate) fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signature = self.pair.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().to_vec()
    }
}

/// A program, killed with its test also when the test fails.
pub(crate) struct Running(pub(crate) Child, pub(crate) SocketAddr);

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

pub(crate) fn free_port() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

fn ready(health: SocketAddr) -> bool {
    let Ok(mut socket) = TcpStream::connect(health) else {
        return false;
    };
    drop(socket.set_read_timeout(Some(Duration::from_secs(5))));
    let mut answer = String::new();
    drop(socket.write_all(b"GET /readyz HTTP/1.1\r\nhost: a\r\n\r\n"));
    drop(socket.read_to_string(&mut answer));
    answer.starts_with("HTTP/1.1 200")
}

pub(crate) struct Cell {
    pub(crate) folder: PathBuf,
    pub(crate) database: String,
    pub(crate) name: String,
    pub(crate) authority: Authority,
}

impl Cell {
    pub(crate) fn folder(&self, name: &str, part: Part, files: &[(&str, Vec<u8>)]) -> PathBuf {
        let folder = self.folder.join(name);
        std::fs::create_dir_all(folder.join("keys")).unwrap();
        for (file, content) in files {
            std::fs::write(folder.join("keys").join(file), content).unwrap();
        }
        let own = self.authority.issue(&[&home(part).identity(part)], NOW);
        self.authority.folder(&folder.join("certificates"), &own);
        folder
    }

    pub(crate) fn spawn(program: &Path, folder: &Path, settings: &str) -> Child {
        std::fs::write(folder.join("program.conf"), settings).unwrap();
        let log = std::fs::File::create(folder.join("log")).unwrap();
        Command::new(program)
            .arg(folder.join("program.conf"))
            .env_clear()
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .unwrap()
    }

    /// Stops a program as a power cut does and starts it again where it was.
    pub(crate) fn restart(&self, mut running: Running, program: &Path, part: Part) -> Running {
        drop(running.0.kill());
        drop(running.0.wait());
        let folder = self.folder.join(part.name().replace('/', "-"));
        let settings = std::fs::read_to_string(folder.join("program.conf")).unwrap();
        let health = settings
            .lines()
            .find_map(|line| line.strip_prefix("server.health = "))
            .unwrap()
            .parse()
            .unwrap();
        running.0 = Self::spawn(program, &folder, &settings);
        for _ in 0..200 {
            if ready(health) {
                return running;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the program did not come back");
    }

    /// Writes the folders of one program of the parts and starts it.
    pub(crate) fn start(
        &self,
        program: &Path,
        part: Part,
        files: &[(&str, Vec<u8>)],
        more: &str,
    ) -> Running {
        let folder = self.folder(&part.name().replace('/', "-"), part, files);
        let (listen, health) = (free_port(), free_port());
        let at = folder.to_str().unwrap();
        let file = format!(
            "cell.id = {CELL}\ncell.environment = test\nserver.listen = {listen}\n\
             server.health = {health}\nserver.shutdownGrace = 5s\n\
             database.address = {}\ndatabase.name = {}\n\
             institution = ins_01m8qedc00e008000000000001\n\
             certificates.folder = {at}/certificates\nkeys.folder = {at}/keys\n{more}",
            self.database, self.name
        );
        let mut child = Self::spawn(program, &folder, &file);
        for _ in 0..200 {
            if ready(health) {
                return Running(child, listen);
            }
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = std::fs::read_to_string(folder.join("log")).unwrap();
        panic!("{} not ready: {log}", part.name());
    }

    /// One call that the portal brings.
    pub(crate) async fn call(
        &self,
        (to, part): (&Running, Part),
        service: &'static str,
        operation: &str,
        (body, pass): (&str, Option<&str>),
    ) -> (u16, Value) {
        static KEYS: AtomicU32 = AtomicU32::new(1);
        let edge = Part::Edge(EdgePart::Portal);
        let identity = self.authority.issue(&[&home(part).identity(edge)], NOW);
        let folder = self
            .authority
            .folder(&self.folder.join("portal"), &identity);
        let source = Arc::new(FolderSource::new(folder));
        let target = Target {
            part,
            address: to.1,
            service,
            boundaries: Boundaries::default(),
        };
        let key = format!(
            "01890000-0000-7000-8000-{:012}",
            KEYS.fetch_add(1, Ordering::SeqCst)
        );
        let mut headers = vec![("wallet-key", key.as_str())];
        headers.extend(pass.map(|pass| ("wallet-pass", pass)));
        let request = Request {
            operation,
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time: Duration::from_secs(10),
            headers: &headers,
        };
        let answer = client::call(source, home(edge), &target, request, Arc::new(SystemClock));
        let Answer { status, body } = answer.await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }
}

/// The pass of one request with this token and this browser key.
pub(crate) fn pass(token: &str, browser: &Signer, op: &str) -> String {
    static NONCE: AtomicU32 = AtomicU32::new(1);
    let now = kit_ids::Clock::now(&SystemClock)
        .unix_millis()
        .cast_unsigned();
    let iat = proofs::Instant::from_millis(now).unwrap().write();
    let content = url(Hash::of(b"{}").as_bytes());
    let mut nonce = [0; 16];
    nonce[..4].copy_from_slice(&NONCE.fetch_add(1, Ordering::SeqCst).to_be_bytes());
    let nonce = url(&nonce);
    let signed = signed_bytes(token, op, &content, &iat, &nonce).unwrap();
    let (signature, key) = (url(&browser.sign(&signed)), url(&browser.public()));
    format!(
        r#"{{"bh":"{content}","iat":"{iat}","key":"{key}","nonce":"{nonce}","op":"{op}","sig":"{signature}","token":"{token}"}}"#
    )
}

/// One sign-in: the status of the step that ended it, and the answer.
pub(crate) async fn sign_in(
    cell: &Cell,
    staff: (&Running, Part),
    security_key: &Signer,
    browser: &Signer,
) -> (u16, Value) {
    let body = json!({ "browserKey": base64(&browser.public()) }).to_string();
    let (status, begun) = cell
        .call(staff, STAFF_SERVICE, "BeginSignIn", (&body, None))
        .await;
    if status != 200 {
        return (status, begun);
    }
    let challenge = from_base64(begun["challenge"].as_str().unwrap());
    let client = format!(
        r#"{{"type":"webauthn.get","challenge":"{}","origin":"{PORTAL}","crossOrigin":false}}"#,
        url(&challenge)
    );
    let data = [
        Hash::of(RELYING.as_bytes()).as_bytes().as_slice(),
        &[0x05],
        &COUNTED
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            .to_be_bytes(),
    ]
    .concat();
    let signed = [data.as_slice(), Hash::of(client.as_bytes()).as_bytes()].concat();
    let body = json!({
        "ceremonyId": begun["ceremonyId"],
        "signature": {
            "credentialId": base64(CREDENTIAL),
            "nonce": base64(&challenge),
            "authenticatorData": base64(&data),
            "clientDataJson": base64(client.as_bytes()),
            "signature": base64(&security_key.sign(&signed)),
        }
    });
    cell.call(
        staff,
        STAFF_SERVICE,
        "FinishSignIn",
        (&body.to_string(), None),
    )
    .await
}
