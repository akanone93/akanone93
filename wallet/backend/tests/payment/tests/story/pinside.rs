// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN service with its database, its keys, the staff keys of its lists and a connector
//! for face checks.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_testdb::TestDb;
use proofs::{
    Algorithm, Common, Connector, Draft, Effect, Env, Hash, Instant, Kind, Object, PartyId,
    PersonSeen, PersonWay, Seen, StaffContent, StaffId, StaffKey, StaffKeys, StaffKind, Text,
    Tolerance, Value, Word,
};
use tokio::sync::OnceCell;
use tokio_postgres::{Config, NoTls};
use wallet_pin::{
    EnvelopeKey, Guard, List, ListChange, ListEntry, Machine, NotConfirmed, Part, PartKey,
    PinReport, PinService, Setup, Source as _, StaffEvidence, WebPlace, WebPlaces,
};

use crate::keys::{ENVELOPE_KEY, PROOF_KEY, TestKeys, VERIFIER_KEY, public_of, sign, signer};

pub(crate) const CELL: &str = "cel_01jv000000e00800000000000c";
pub(crate) const SERVICE: &str = "spiffe://cel_01jv000000e00800000000000c.test/pin";

pub(crate) type Service = PinService<TestKeys, Reports, Machine>;

pub(crate) fn w<W: Word>(text: &str) -> W {
    W::read(text).unwrap_or_else(|_| panic!("{text}"))
}

pub(crate) fn now() -> Instant {
    Machine.now().unwrap()
}

pub(crate) fn later(millis: u64) -> Instant {
    Instant::from_millis(now().as_millis() + millis).unwrap()
}

/// The guard as far as the PIN service speaks to it; the guard is not part of this story.
#[derive(Clone, Default)]
pub(crate) struct Reports;

impl Guard for Reports {
    fn report_pin_set(
        &self,
        _: &PinReport,
    ) -> impl Future<Output = Result<(), NotConfirmed>> + Send {
        std::future::ready(Ok(()))
    }
}

/// A part outside that signs statements.
struct Signer {
    kid: &'static str,
    issuer: &'static str,
    key: EcdsaKeyPair,
}

impl Signer {
    fn new(kid: &'static str, issuer: &'static str) -> Self {
        Self {
            kid,
            issuer,
            key: signer(),
        }
    }

    fn part(&self, keys: &[&Self]) -> Part {
        let of = |signer: &&Self| PartKey {
            kid: w(signer.kid),
            alg: Algorithm::Es256,
            public: public_of(&signer.key).to_vec(),
        };
        Part {
            name: w(self.issuer),
            keys: keys.iter().map(of).collect(),
        }
    }

    fn statement<T: Kind>(&self, (at, jti): (Instant, &str), life: u64, body: &T) -> String {
        let common = Common {
            iss: w(self.issuer),
            aud: vec![w(SERVICE)],
            cell: w(CELL),
            env: Env::Test,
            iat: at,
            exp: Instant::from_millis(at.as_millis() + life).unwrap(),
            jti: w(jti),
        };
        let draft = Draft::new(Algorithm::Es256, &w(self.kid), &common, body).unwrap();
        let signature = sign(&self.key, draft.bytes());
        draft.sign(&signature).unwrap().as_str().to_owned()
    }
}

fn place(name: &str) -> WebPlace {
    WebPlace {
        origin: format!("https://{name}.example"),
        rp_id: format!("{name}.example"),
    }
}

/// The security key of a member of staff: hardware.
struct Staff {
    id: StaffId,
    key: EcdsaKeyPair,
    listed: StaffKey,
}

impl Staff {
    fn new(number: u32) -> Self {
        let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
        let id: StaffId = w(&format!("stf_01jv{number:022}"));
        let public: [u8; 65] = key.public_key().as_ref().try_into().unwrap();
        let credential = format!("credential of {}", id.write());
        let days = (w("2026-01-01"), w("2029-12-31"));
        let listed = StaffKey::new(id.clone(), credential.as_bytes(), &public, days).unwrap();
        Self { id, key, listed }
    }

    fn sign(&self, content: &StaffContent, place: &WebPlace) -> StaffEvidence {
        let nonce = [7; 32];
        let challenge = content.challenge(&nonce).unwrap().write();
        let client = format!(
            r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{}","crossOrigin":false}}"#,
            place.origin
        );
        let mut authenticator = Hash::of(place.rp_id.as_bytes()).as_bytes().to_vec();
        authenticator.extend([0b101, 0, 0, 0, 1]);
        let client_hash = Hash::of(client.as_bytes());
        let signed = [authenticator.as_slice(), client_hash.as_bytes()].concat();
        let signature = self.key.sign(&SystemRandom::new(), &signed).unwrap();
        let listed = self.listed.write();
        StaffEvidence {
            content: content.write().unwrap().into_bytes(),
            nonce,
            credential: w(listed.split(';').nth(1).unwrap()),
            authenticator_data: authenticator,
            client_data_json: client.into_bytes(),
            signature: signature.as_ref().to_vec(),
        }
    }
}

static TEMPLATE: OnceCell<u16> = OnceCell::const_new();
static NEXT: AtomicU32 = AtomicU32::new(0);

async fn connect(config: Config) -> tokio_postgres::Client {
    let (client, connection) = config.connect(NoTls).await.unwrap();
    tokio::spawn(connection);
    client
}

fn config(port: u16, user: &str, database: &str) -> Config {
    let mut config = Config::new();
    config.host("127.0.0.1").port(port);
    config.user(user).dbname(database);
    config
}

/// The port of the server of the tests, and the migrations of the PIN service in a template.
async fn template(server: &TestDb) -> u16 {
    let start = std::env::var("WALLET_DB_CONTAINER");
    let start = start.unwrap_or_else(|_| "wallet-testdb".to_owned());
    let name = format!("{start}-{}", std::process::id());
    let asked = Command::new("docker")
        .args(["port", &name, "5432/tcp"])
        .output()
        .unwrap();
    let answer = String::from_utf8(asked.stdout).unwrap();
    let port = answer.lines().next().unwrap().rsplit(':').next().unwrap();
    let port: u16 = port.parse().unwrap();
    let _ = server.ask("CREATE DATABASE template_pin");
    let owner = connect(config(port, "postgres", "template_pin")).await;
    for (_, sql) in wallet_pin::MIGRATIONS {
        owner.batch_execute(sql).await.unwrap();
    }
    port
}

/// The PIN service over a database of its own.
pub(crate) struct PinSide {
    pub(crate) service: Arc<Service>,
    pub(crate) keys: TestKeys,
    connector: Signer,
    seen: AtomicU32,
}

impl PinSide {
    pub(crate) async fn new(server: &TestDb) -> Self {
        let port = *TEMPLATE.get_or_init(|| template(server)).await;
        let name = format!("pin_{}", NEXT.fetch_add(1, Ordering::SeqCst));
        // Copying a template fails while another copy of it runs.
        let create = format!("CREATE DATABASE {name} TEMPLATE template_pin");
        for attempt in 0.. {
            match server.psql("postgres", &[&create]) {
                Ok(_) => break,
                Err(fault) => assert!(attempt < 100, "{fault}"),
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let keys = TestKeys::new();
        let gateway = Signer::new("gateway-1", "gateway");
        let watch = Signer::new("watch-1", "watch");
        let custodians = [
            Signer::new("custodian-1", "key-ceremony"),
            Signer::new("custodian-2", "key-ceremony"),
        ];
        let from = Instant::from_millis(now().as_millis() - 86_400_000).unwrap();
        let setup = Setup {
            cell: w(CELL),
            env: Env::Test,
            name: w(SERVICE),
            readers: vec![w("identity"), w("guard")],
            envelope_keys: vec![EnvelopeKey {
                kid: w(ENVELOPE_KEY),
                public: keys.0.envelope_public,
                document: b"envelope key 1".to_vec(),
                from,
                until: later(400 * 86_400_000),
            }],
            verifier_key: w(VERIFIER_KEY),
            proof_key: w(PROOF_KEY),
            gateway: gateway.part(&[&gateway]),
            watch: watch.part(&[&watch]),
            custodians: custodians[0].part(&[&custodians[0], &custodians[1]]),
            places: WebPlaces {
                portal: place("portal"),
                console: place("console"),
            },
            tolerance: Tolerance::default(),
            comparisons: 4,
        };
        let pool = wallet_pin::pool(config(port, "wallet_pin", &name), NoTls, 12).unwrap();
        let service = PinService::new(pool, keys.clone(), Reports, Machine, setup).unwrap();
        let side = Self {
            service: Arc::new(service),
            keys,
            connector: Signer::new("face-1", "connector-face"),
            seen: AtomicU32::new(0),
        };
        side.enter_connector(&custodians).await;
        side
    }

    /// The key ceremony, then two members of staff enter the key of the connector.
    async fn enter_connector(&self, custodians: &[Signer; 2]) {
        let staff: Vec<Staff> = (1..=4).map(Staff::new).collect();
        let body = StaffKeys {
            n: 1,
            before: None,
            keys: staff.iter().map(|one| one.listed.clone()).collect(),
        };
        let jti = format!("skl_01jv{:022}", 1);
        // Both sign one payload, so it has one instant.
        let at = now();
        let [first, second] = custodians
            .each_ref()
            .map(|one| one.statement((at, &jti), 3_600_000, &body).into_bytes());
        let ceremony = ListEntry {
            list: List::StaffKeyList,
            change: ListChange::Add,
            content: first,
            signatures: Vec::new(),
            co_signed: second,
        };
        self.service.apply_entries(&[ceremony]).await.unwrap();
        let public = public_of(&self.connector.key);
        let coordinate = |from: usize| {
            let part: [u8; 32] = public[from..from + 32].try_into().unwrap();
            Value::Text(Hash::from(part).write())
        };
        let text = |text: &str| Value::Text(text.to_owned());
        let mut complete = Object::new();
        for (member, value) in [
            ("list", text("connector_key")),
            ("change", text("add")),
            ("kid", text(self.connector.kid)),
            ("alg", text("ES256")),
            ("iss", text(self.connector.issuer)),
            ("x", coordinate(1)),
            ("y", coordinate(33)),
        ] {
            complete.put(member, value).unwrap();
        }
        let complete = complete.write().into_bytes();
        let order = StaffContent {
            kind: StaffKind::Access,
            op: w::<Text>("staff.Change"),
            reference: w(self.connector.kid),
            digest: Hash::of(&complete),
            effect: Effect::Neutral,
            amount: None,
            currency: None,
            to: None,
            not_before: now(),
            expires: later(600_000),
        };
        assert_ne!(staff[0].id, staff[1].id);
        let entry = ListEntry {
            list: List::ConnectorKey,
            change: ListChange::Add,
            content: complete,
            signatures: vec![
                staff[0].sign(&order, &place("portal")),
                staff[1].sign(&order, &place("console")),
            ],
            co_signed: Vec::new(),
        };
        self.service.apply_entries(&[entry]).await.unwrap();
    }

    /// The statement of the connector: this person was seen alive, for exactly this content.
    pub(crate) fn face(&self, person: PartyId, content: &[u8]) -> Vec<u8> {
        let body = Connector {
            connector: w("face"),
            external_ref: w("check-1"),
            raw_hash: Hash::of(b"answer"),
            seen: Seen::Person(PersonSeen {
                subject: person,
                content: Some(Hash::of(content)),
                way: PersonWay::Face,
                network_time: now(),
            }),
        };
        let jti = format!("seen-{}", self.seen.fetch_add(1, Ordering::SeqCst));
        self.connector
            .statement((now(), &jti), 60_000, &body)
            .into_bytes()
    }
}
