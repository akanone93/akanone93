// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A cell for the tests: the parts that sign, a database for each test from one template, and a
//! simulator of the external system without encryption.

mod db;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use aws_lc_rs::agreement::{ECDH_P256, PrivateKey};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_ASN1_SIGNING, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair,
};
use deadpool_postgres::{Manager, Pool};
use proofs::{
    Algorithm, Amount, CellId, Common, Currency, Draft, Env, Hash, Instant, Instruction, Key, Keys,
    Kind, Ordered, Owner, Permit, ProofClass, Restriction, Scope, Stop, StopAction, Text,
    Tolerance, Word,
};
use tokio::sync::Notify;
use tokio_postgres::{Client, NoTls};
use wallet_gate::{
    Approver, Clock, Gate, Installation, KeyService, Message, Origins, Outbound, Part, Proof,
    Reply, Secret, StaffSignature, Transport,
};

use db::{config, connect};

pub const NOON: u64 = 1_900_000_000_000;
pub const CREDENTIAL: &str = "s3cr3t-credential-of-netx";
pub const SENDER: &str = "WalletCash";

pub const REGISTRATION: &str = r#"{"system":"netx","version":1,"address":"https://api.netx.example",
"credential_header":"x-api-key","operations":[
{"name":"pay","method":"POST","path":"/payments","format":"json","headers":["content-type"],
"max_bytes":2048,"most_count":3,"most_amount":1000000,"record":"full","also":["/kind"],
"money":{"amount":"/amount","amount_form":"decimal","amount_type":"text","currency":"/currency",
"reference":"/ref","destination":["bank:",{"at":"/bank"},":",{"at":"/account"}],"status":"/status"}},
{"name":"enquiry","method":"POST","path":"/enquiry","format":"json","headers":[],
"max_bytes":512,"most_count":2,"most_amount":0,"record":"hash","also":["/account"]},
{"name":"file","method":"POST","path":"/files","format":"columns","columns":5,"headers":[],
"max_bytes":2048,"most_count":10,"most_amount":1000000,"record":"full","also":[],
"money":{"amount":"2","amount_form":"minor","amount_type":"text","currency":"3","reference":"4",
"destination":["bank:",{"at":"0"},":",{"at":"1"}],"status":"/status"}},
{"name":"text","method":"POST","path":"/sms","format":"json","headers":[],"max_bytes":1024,
"most_count":10,"most_amount":5000000,"record":"full","also":["/to"],
"cash":{"sender":"/from","text":"/body","name":"WalletCash","others":["WalletInfo"],
"template":"Hand over {currency} {amount}, reference {reference}","status":"/status"}},
{"name":"iso","method":"POST","path":"/iso","format":"xml","headers":[],"max_bytes":1024,
"most_count":10,"most_amount":1000000,"record":"full","also":[],
"money":{"amount":"/Doc/Amt","amount_form":"decimal","amount_type":"text","currency":"/Doc/Amt/@Ccy",
"reference":"/Doc/Ref","destination":["bank:",{"at":"/Doc/Bank"},":",{"at":"/Doc/Acct"}],
"status":"/Doc/Sts"}},
{"name":"fields","method":"POST","path":"/fields","format":"fixed","answer":"json","headers":[],
"fields":[{"name":"bank","width":6},{"name":"account","width":10},{"name":"amount","width":12},
{"name":"currency","width":3},{"name":"reference","width":12}],"max_bytes":128,"most_count":10,
"most_amount":1000000,"record":"full","also":[],
"money":{"amount":"amount","amount_form":"minor","amount_type":"text","currency":"currency",
"reference":"reference","destination":["bank:",{"at":"bank"},":",{"at":"account"}],
"status":"/status"}}]}"#;

pub fn id<T: Word>(prefix: &str, n: u64) -> T {
    T::read(&format!("{prefix}_01jv{n:022}")).unwrap()
}

pub fn text(value: &str) -> Text {
    Text::read(value).unwrap()
}

pub fn at(millis: u64) -> Instant {
    Instant::from_millis(millis).unwrap()
}

fn etb() -> Currency {
    Currency::read("ETB").unwrap()
}

fn identity(name: &str) -> String {
    let cell: CellId = id("cel", 0);
    format!("spiffe://{}.{}/{name}", cell.write(), Env::Test.write())
}

#[derive(Clone, Copy)]
pub struct Pair(u8);

impl Pair {
    fn parts(self) -> ([u8; 32], Vec<u8>) {
        let mut private = [7; 32];
        private[31] = self.0;
        let agrees = PrivateKey::from_private_key(&ECDH_P256, &private).unwrap();
        let public = agrees.compute_public_key().unwrap().as_ref().to_vec();
        (private, public)
    }

    pub fn public(self) -> Vec<u8> {
        self.parts().1
    }

    pub fn sign(self, bytes: &[u8], asn1: bool) -> Vec<u8> {
        let (private, public) = self.parts();
        let algorithm = if asn1 {
            &ECDSA_P256_SHA256_ASN1_SIGNING
        } else {
            &ECDSA_P256_SHA256_FIXED_SIGNING
        };
        let pair = EcdsaKeyPair::from_private_key_and_public_key(algorithm, &private, &public);
        let signed = pair.unwrap().sign(&SystemRandom::new(), bytes).unwrap();
        signed.as_ref().to_vec()
    }
}

pub const ENGINE: (&str, Pair) = ("engine", Pair(1));
pub const GUARD: (&str, Pair) = ("guard", Pair(2));
pub const WATCH: (&str, Pair) = ("watch", Pair(3));

fn part<T: Kind>((name, pair): (&str, Pair)) -> Part {
    let kid = text(&format!("{name}-1"));
    let iss = text(&identity(name));
    let key = Key::new::<T>(
        kid,
        Algorithm::Es256,
        iss,
        id("cel", 0),
        Env::Test,
        &pair.public(),
    );
    Part {
        identity: identity(name),
        keys: Keys::new(vec![key.unwrap()]).unwrap(),
    }
}

/// A statement of a part for the gate.
pub fn signed<T: Kind>(
    (name, pair): (&str, Pair),
    jti: &str,
    (iat, exp): (u64, u64),
    cell: u64,
    body: &T,
) -> String {
    let common = Common {
        iss: text(&identity(name)),
        aud: vec![text(&identity("gate-netx"))],
        cell: id("cel", cell),
        env: Env::Test,
        iat: at(iat),
        exp: at(exp),
        jti: text(jti),
    };
    let kid = text(&format!("{name}-1"));
    let draft = Draft::new(Algorithm::Es256, &kid, &common, body).unwrap();
    let signature = pair.sign(draft.bytes(), false);
    draft.sign(&signature).unwrap().as_str().to_owned()
}

/// ETB 500.00 to account 1000123 of bank BKQ1.
pub fn instruction(n: u64) -> Instruction {
    Instruction {
        movement: Ordered::Movement(id("mov", n)),
        act: text("instant_out"),
        exit: proofs::Exit::Network,
        connector: Some(text("netx")),
        op: Some(text("pay")),
        request_key: text(&format!("request-{n}")),
        amount: Amount::new(50_000).unwrap(),
        currency: etb(),
        from: id("lac", 1),
        to: text("bank:BKQ1:1000123"),
        payer: Owner::Party(id("pty", 1)),
        class: ProofClass::Person,
        not_after: at(NOON + 600_000),
    }
}

/// Instruction and the permit that the guard gives for it.
pub fn proof_of(n: u64, wanted: &Instruction, cell: u64) -> Proof {
    let times = (NOON, wanted.not_after.as_millis());
    let name = id::<proofs::InstructionId>("itr", n).write();
    let made = signed(ENGINE, &name, times, cell, wanted);
    let permit = Permit {
        instruction: Hash::of(made.as_bytes()),
        request_key: wanted.request_key.clone(),
        connector: wanted.connector.clone(),
        op: wanted.op.clone(),
        amount: wanted.amount,
        currency: wanted.currency.clone(),
        to_hash: Hash::of(wanted.to.as_str().as_bytes()),
    };
    let name = id::<proofs::PermitId>("prm", n).write();
    Proof {
        permit: signed(GUARD, &name, times, cell, &permit),
        instruction: made,
    }
}

pub fn proof(n: u64) -> Proof {
    proof_of(n, &instruction(n), 0)
}

pub fn stop(n: u64, scope: Scope) -> String {
    let level = (scope == Scope::Cell).then_some(proofs::ServiceLevel::Normal);
    let order = Stop {
        n,
        action: StopAction::Restrict(proofs::Restrict {
            restriction: Restriction::Stop,
            scope,
            level,
        }),
        reason: text("signal"),
        until: None,
    };
    let name = id::<proofs::StopId>("stp", n).write();
    signed(WATCH, &name, (NOON, NOON + 60_000), 0, &order)
}

pub fn body(amount: &str, account: &str, n: u64) -> String {
    format!(
        r#"{{"kind":"credit","amount":"{amount}","currency":"ETB","bank":"BKQ1","account":"{account}","ref":"request-{n}"}}"#
    )
}

pub fn message(operation: &str, path: &str, body: &str) -> Message {
    Message {
        operation: operation.to_owned(),
        method: "POST".to_owned(),
        path: path.to_owned(),
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

pub fn payment(n: u64) -> Message {
    message("pay", "/payments", &body("500.00", "1000123", n))
}

/// What reached the external system.
#[derive(Clone)]
pub struct Sent {
    pub target: String,
    pub credential: Vec<u8>,
    pub body: Vec<u8>,
}

/// The external system: it answers what the test has put down, else "accepted".
#[derive(Clone, Default)]
pub struct Simulator {
    pub received: Arc<Mutex<Vec<Sent>>>,
    pub replies: Arc<Mutex<VecDeque<Option<Reply>>>>,
    /// Where set, a request arrives and no answer comes until it is notified.
    pub hold: Arc<Mutex<Option<Arc<Notify>>>>,
    pub arrived: Arc<Notify>,
}

pub fn reply(code: u16, body: &str) -> Reply {
    Reply {
        code,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

impl Simulator {
    pub fn count(&self) -> usize {
        self.received.lock().unwrap().len()
    }
}

impl Transport for Simulator {
    async fn send(&self, request: Outbound<'_>) -> Option<Reply> {
        self.received.lock().unwrap().push(Sent {
            target: format!("{}{}", request.address, request.path),
            credential: request.credential.expose().to_vec(),
            body: request.body.to_vec(),
        });
        self.arrived.notify_one();
        let hold = self.hold.lock().unwrap().clone();
        if let Some(hold) = hold {
            hold.notified().await;
        }
        let next = self.replies.lock().unwrap().pop_front();
        next.unwrap_or_else(|| Some(reply(200, r#"{"status":"accepted"}"#)))
    }
}

/// The key service. What it seals is turned over, so that no test reads it by chance.
pub struct Keyring(Text);

impl KeyService for Keyring {
    fn key_id(&self) -> &Text {
        &self.0
    }

    async fn sign(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        Some(Pair(9).sign(bytes, false))
    }

    async fn seal_for_watch(&self, clear: &[u8]) -> Option<Vec<u8>> {
        Some(clear.iter().map(|byte| byte ^ 0x5a).collect())
    }

    async fn credential(&self, _: &Text) -> Option<Secret> {
        Some(Secret::new(CREDENTIAL.as_bytes().to_vec()))
    }
}

#[derive(Clone)]
pub struct At(pub Arc<AtomicU64>);

impl Clock for At {
    fn now(&self) -> Instant {
        at(self.0.load(Ordering::SeqCst))
    }
}

pub type Netx = Gate<Keyring, Simulator, At>;

const STAFF: [(u8, &str); 2] = [(11, "stf-1"), (12, "stf-2")];

fn origins() -> Origins {
    Origins {
        portal: "https://portal.example".to_owned(),
        console: "https://console.example".to_owned(),
        relying_party: "example".to_owned(),
    }
}

pub fn installation() -> Installation {
    let approvers = STAFF.map(|(n, staff)| Approver {
        staff: staff.to_owned(),
        credential: vec![n],
        public: Pair(n).public(),
    });
    Installation {
        cell: id("cel", 0),
        env: Env::Test,
        identity: identity("gate-netx"),
        system: text("netx"),
        tolerance: Tolerance::from_millis(1000).unwrap(),
        engine: part::<Instruction>(ENGINE),
        guard: part::<Permit>(GUARD),
        watch: part::<Stop>(WATCH),
        connector: identity("connector-netx"),
        connector_part: text("connector-netx"),
        approvers: approvers.into(),
        origins: origins(),
    }
}

/// The signatures of these two persons over this registration.
pub fn signatures(registration: &str, who: [u8; 2]) -> Vec<StaffSignature> {
    let content = proofs::StaffContent {
        kind: proofs::StaffKind::Config,
        op: text("gate.Register"),
        reference: text("netx"),
        digest: Hash::of(registration.as_bytes()),
        effect: proofs::Effect::Loosens,
        amount: None,
        currency: None,
        to: None,
        not_before: at(NOON - 1000),
        expires: at(NOON + 600_000),
    };
    let written = content.write().unwrap();
    who.map(|n| {
        let nonce = [n; 32];
        let challenge = content.challenge(&nonce).unwrap().write();
        let client = format!(
            r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"https://console.example","crossOrigin":false}}"#
        )
        .into_bytes();
        let mut authenticator = Hash::of(b"example").as_bytes().to_vec();
        authenticator.extend_from_slice(&[5, 0, 0, 0, 1]);
        let bytes = [authenticator.as_slice(), Hash::of(&client).as_bytes()].concat();
        StaffSignature {
            content: written.clone(),
            nonce,
            credential: vec![n],
            signature: Pair(n).sign(&bytes, true),
            authenticator_data: authenticator,
            client_data_json: client,
        }
    })
    .into()
}

/// A gate statement as the watch checks it.
pub fn verified(statement: &str) -> proofs::Statement<proofs::Checked<proofs::Gate>> {
    let cell = id("cel", 0);
    let expected = proofs::Expected {
        issuer: &identity("gate-netx"),
        audience: &identity("watch"),
        cell: &cell,
        env: Env::Test,
        now: at(NOON),
        tolerance: Tolerance::from_millis(1000).unwrap(),
    };
    let key = Key::new::<proofs::Gate>(
        text("gate-1"),
        Algorithm::Es256,
        text(expected.issuer),
        id("cel", 0),
        Env::Test,
        &Pair(9).public(),
    );
    let keys = Keys::new(vec![key.unwrap()]).unwrap();
    let received = proofs::Statement::received(statement.to_owned());
    let unused = received.verify::<proofs::Gate>(&expected, &keys).unwrap();
    let entry = unused.entry();
    unused.use_once(entry.entered()).unwrap()
}

pub struct World {
    port: u16,
    name: String,
    pub owner: Client,
    pub at: At,
    pub outside: Simulator,
    pub gate: Arc<Netx>,
}

impl World {
    pub async fn new() -> Self {
        let (port, name) = db::create().await;
        let owner = connect(port, "postgres", &name).await.unwrap();
        let at = At(Arc::new(AtomicU64::new(NOON)));
        let outside = Simulator::default();
        let gate = Arc::new(instance(port, &name, at.clone(), outside.clone()));
        let world = Self {
            port,
            name,
            owner,
            at,
            outside,
            gate,
        };
        world.register(&world.gate, REGISTRATION).await;
        world
    }

    pub async fn register(&self, gate: &Netx, registration: &str) {
        let signatures = signatures(registration, [11, 12]);
        let bytes = registration.as_bytes();
        gate.register(bytes, &signatures).await.unwrap();
    }

    /// Another instance on the same database, as after a restart.
    pub async fn second(&self) -> Netx {
        let gate = instance(self.port, &self.name, self.at.clone(), self.outside.clone());
        self.register(&gate, REGISTRATION).await;
        gate
    }

    pub async fn as_module(&self) -> Client {
        connect(self.port, "wallet_gate", &self.name).await.unwrap()
    }

    pub async fn count(&self, query: &str) -> i64 {
        self.owner.query_one(query, &[]).await.unwrap().get(0)
    }

    pub fn connector(&self) -> String {
        identity("connector-netx")
    }

    pub fn watch(&self) -> String {
        identity("watch")
    }
}

fn instance(port: u16, name: &str, at: At, outside: Simulator) -> Netx {
    let manager = Manager::new(config(port, "wallet_gate", name), NoTls);
    let pool: Pool = Pool::builder(manager).max_size(4).build().unwrap();
    let keys = Keyring(text("gate-1"));
    Gate::new(pool, installation(), keys, outside, at)
}
