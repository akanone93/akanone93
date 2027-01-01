// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The server of `configuration` as a test needs it: it serves releases that two persons have
//! signed, and each one that [`Configured::release`] adds.

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::sign::{Cell, Content, Member, digest_of};
use configuration::{
    ConfigDocument, ConfigEffect, ConfigReleaseEvidence, ConfigReleaseMember, ConfigSignature,
    ConfigSnapshot, WatchSnapshotsRequest, WatchSnapshotsResponse,
};
use kit_contract::{Base64, Body, Call, Code, Door, Halted, Hash, Module, Operation, Wire as _};
use kit_ids::{CellId, Clock as _, Instant, SystemClock, SystemRandom};
use kit_program::ground::{Asked, Audit, Told};
use kit_program::server::{Served, serve};
use kit_program::tls::FolderSource;
use kit_request::{Home, Part};
use kit_telemetry::Buffer;
use proofs::Env;

use super::authority::{Authority, NOW};

const CELL: &str = "cel_01m8qedc00e008000000000001";
const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";
const AUTHOR: &str = "stf_01jv000000e008000000000001";
const LINE: u8 = 7;
const SIGNERS: [(&str, u8); 2] = [
    ("stf_01jv000000e008000000000002", 8),
    ("stf_01jv000000e008000000000003", 9),
];

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

fn base64(bytes: &[u8]) -> Base64 {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let mut bits = 0_u32;
        for at in 0..3 {
            bits = bits << 8 | u32::from(part.get(at).copied().unwrap_or(0));
        }
        for at in 0..4_usize {
            let letter = LETTERS[(bits >> (18 - 6 * at) & 63) as usize];
            text.push(if at <= part.len() {
                char::from(letter)
            } else {
                '='
            });
        }
    }
    Base64::parse(&text).unwrap()
}

/// The releases so far.
type Releases = Arc<Mutex<Vec<ConfigSnapshot>>>;

#[derive(Clone)]
struct Holding(Releases, Arc<AtomicBool>);

impl Door for Holding {
    fn operations(&self) -> &'static [Operation] {
        configuration::OPERATIONS
    }

    async fn call(&self, _: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        assert_eq!(operation, "WatchSnapshots");
        if self.1.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        let after = WatchSnapshotsRequest::accept(request.into_value())
            .unwrap()
            .after_number;
        let newer = || {
            let all = self.0.lock().unwrap();
            all.iter()
                .filter(|s| s.number > after)
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut snapshots = newer();
        // The answer comes as soon as there is a newer one, so that a test need not wait.
        for _ in 0..40 {
            if !snapshots.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
            snapshots = newer();
        }
        let answer = WatchSnapshotsResponse {
            snapshots,
            switches: Vec::new(),
        };
        Ok(Body::new(answer.write()))
    }
}

#[derive(Clone)]
struct Unrecorded;

impl Audit for Unrecorded {
    fn record(&self, _: &Asked, _: Told) -> impl Future<Output = bool> + Send {
        std::future::ready(true)
    }
}

pub struct Configured {
    releases: Releases,
    silent: Arc<AtomicBool>,
    server: tokio::task::JoinHandle<()>,
}

impl Configured {
    /// Writes the pack and the trusted keys into the folder of an installation, serves the
    /// configuration with these values of the institution, and gives the lines of the file of
    /// the program that lead there.
    pub async fn new(folder: &Path, authority: &Authority, values: &str) -> (Self, String) {
        files(folder);
        let part = Part::home(Module::Configuration).unwrap();
        let home = Home {
            cell: CellId::parse(CELL).unwrap(),
            env: Env::Test,
            part,
        };
        let own = authority.issue(&[&home.identity(part)], NOW);
        let source = FolderSource::new(authority.folder(&folder.join("configuration"), &own));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address: SocketAddr = listener.local_addr().unwrap();
        let releases = Releases::default();
        let silent = Arc::default();
        let door = Holding(releases.clone(), Arc::clone(&silent));
        let served = Served {
            home,
            service: "wallet.v1.ConfigService",
            operations: configuration::OPERATIONS,
            shared: &[],
            door: move |_: Asked| door.clone(),
            audit: Unrecorded,
            source: Arc::new(source),
            time: Arc::new(SystemClock),
            random: Arc::new(SystemRandom),
            sink: Arc::new(Buffer::new(64)),
            purposes: None,
            intake: None,
            relay: None,
        };
        let server = tokio::spawn(async move {
            let never = std::future::pending();
            serve(served, listener, never, Duration::ZERO)
                .await
                .unwrap();
        });
        let configured = Self {
            releases,
            silent,
            server,
        };
        configured.release(values);
        let at = folder.to_str().unwrap();
        let lines = format!(
            "pack.file = {at}/pack.json\n\
             configuration.address = {address}\n"
        );
        (configured, lines)
    }

    /// Activates a release in which the institution has these values, `"key":"value",…`.
    pub fn release(&self, values: &str) {
        self.release_with(values, &[]);
    }

    /// The same with these documents beside that of the institution, each as kind, name and
    /// content.
    pub fn release_with(&self, values: &str, documents: &[(&str, &str, &str)]) {
        let mut all = self.releases.lock().unwrap();
        let number = u64::try_from(all.len()).unwrap() + 1;
        let content = format!(r#"{{"languages":["en"],"legalName":"A","values":{{{values}}}}}"#);
        let evidence = all.last().map_or_default(|s| s.evidence.clone());
        let own = ("institution", "default", content.as_str());
        let mut documents = [&[own][..], documents].concat();
        documents.sort_unstable();
        all.push(snapshot(number, &documents, evidence));
    }

    /// The releases after this one, as a program that follows the server gets them.
    #[allow(dead_code, reason = "only the tests that follow the server themselves")]
    pub fn after(&self, number: i64) -> WatchSnapshotsResponse {
        let all = self.releases.lock().unwrap();
        let newer = |s: &&ConfigSnapshot| i64::try_from(s.number).unwrap() > number;
        WatchSnapshotsResponse {
            snapshots: all.iter().filter(newer).cloned().collect(),
            switches: Vec::new(),
        }
    }

    /// From now on nobody answers, not even on an open connection.
    pub fn stop(&self) {
        self.silent.store(true, Ordering::SeqCst);
    }
}

impl Drop for Configured {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn snapshot(
    number: u64,
    documents: &[(&str, &str, &str)],
    mut evidence: Vec<ConfigReleaseEvidence>,
) -> ConfigSnapshot {
    let id = format!("cfg_01jv000000e00800000000000{number}");
    let at = Instant::from_unix_millis(SystemClock.now().unix_millis() - 200_000).unwrap();
    let code = |text: &str| Code::parse(text).unwrap();
    let sum =
        |content: &str| Hash::parse(&hex(digest(&SHA256, content.as_bytes()).as_ref())).unwrap();
    let member = |&(kind, name, content): &(&str, &str, &str)| Member {
        kind: kind.to_owned(),
        name: name.to_owned(),
        number: i64::try_from(number).unwrap(),
        content: content.as_bytes().to_vec(),
        author: AUTHOR.to_owned(),
    };
    let members: Vec<Member> = documents.iter().map(member).collect();
    let signed = Content {
        release: id.clone(),
        digest: digest_of(&members),
        not_before: at,
        effect: ConfigEffect::Loosens,
    };
    let cell = Cell {
        id: CELL.parse().unwrap(),
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    };
    let signatures = SIGNERS.map(|(who, seed)| ConfigSignature {
        signer_id: who.parse().unwrap(),
        key_id: Code::parse("k1").unwrap(),
        signature: base64(pair(seed).sign(&signed.message(&cell, who, at)).as_ref()),
        signed_at: at,
    });
    // The waiting time of a change that loosens has passed since it was signed.
    let since = Instant::from_unix_millis(at.unix_millis() + 100_000).unwrap();
    evidence.push(ConfigReleaseEvidence {
        release_id: id.parse().unwrap(),
        cell_id: CELL.parse().unwrap(),
        change_id: "chg_01jv000000e00800000000000d".parse().unwrap(),
        signatures: signatures.to_vec(),
        content_hashes: documents.iter().map(|(.., content)| sum(content)).collect(),
        effective_at: since,
        effect: ConfigEffect::Loosens,
        not_before: at,
        preparer_id: AUTHOR.parse().unwrap(),
        members: documents
            .iter()
            .map(|(kind, name, _)| ConfigReleaseMember {
                kind: code(kind),
                name: code(name),
                number,
                author_id: AUTHOR.parse().unwrap(),
            })
            .collect(),
    });
    ConfigSnapshot {
        number,
        created_at: since,
        documents: documents
            .iter()
            .map(|(kind, name, content)| ConfigDocument {
                version_id: id.parse().unwrap(),
                kind: code(kind),
                name: code(name),
                number,
                schema_version: 1,
                content: base64(content.as_bytes()),
                content_hash: sum(content),
            })
            .collect(),
        evidence,
    }
}

/// The signed pack of the made-up country with money that exists, and the keys of trust.
fn files(folder: &Path) {
    let release = hex(pair(LINE).public_key().as_ref());
    let mut trust = format!("release-line {release}\nloosen-wait 60\n");
    for (who, seed) in SIGNERS {
        let key = hex(pair(seed).public_key().as_ref());
        writeln!(trust, "staff {who} k1 {key}").unwrap();
    }
    std::fs::write(folder.join("keys/trust"), trust).unwrap();
    let from = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../countries/xt/pack.json"
    );
    let text = std::fs::read_to_string(from).unwrap();
    let text = text.replace("XTS", "ETB").replace("XTT", "RWF");
    let signature = hex(pair(LINE).sign(text.as_bytes()).as_ref());
    std::fs::write(folder.join("pack.json"), text).unwrap();
    std::fs::write(folder.join("pack.json.sig"), signature).unwrap();
}
