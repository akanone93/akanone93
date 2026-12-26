// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, with the module over it, two
//! access administrators and keys that sign as security keys do.

use aws_lc_rs::signature::ECDSA_P256_SHA256_FIXED_SIGNING;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_contract::{
    Admitted, Base64, Call, Channel, Code, Declared, PersonalText, Principal, Refusal,
    SessionToken, Signed, UuidText,
};
use kit_db::{Cause, Context, DbError};
use kit_ids::{CellId, Clock, CredentialId, FixedClock, Instant, SeededRandom, StaffId};
use kit_testdb::TestDb;
use proofs::{Effect, Hash, PersonKey, StaffContent, StaffKind, Word};
use staff::{
    Attested, DirectoryReport, Loaded, Outside, Secrets, SettingsVersion, StaffError, StaffModule,
    StaffSignature, TokenClaims, Trust,
};

pub(crate) const PARTY: &str = "wallet.example";
pub(crate) const PORTAL: &str = "https://ops.wallet.example";
pub(crate) const MODEL: &str = "model-one";
pub(crate) const ADMIN: [&str; 4] = [
    "wallet.staff.view",
    "wallet.staff.administer",
    "wallet.staff.rights",
    "wallet.staff.clients",
];

/// What the parts outside answer; a test changes it while the module runs.
#[derive(Default)]
pub(crate) struct Parts {
    pub(crate) settings: Mutex<Option<Loaded>>,
    pub(crate) reports: Mutex<Vec<DirectoryReport>>,
    pub(crate) stopped: Mutex<Vec<[u8; 32]>>,
    pub(crate) attested: Mutex<BTreeMap<Vec<u8>, Attested>>,
    pub(crate) claims: Mutex<Vec<TokenClaims>>,
    pub(crate) unwatched: std::sync::atomic::AtomicBool,
}

#[derive(Clone)]
pub(crate) struct Around(pub(crate) Arc<Parts>);

impl Outside for Around {
    fn settings(&self) -> Option<Loaded> {
        self.0.settings.lock().unwrap().clone()
    }

    fn token(
        &self,
        claims: &TokenClaims,
        _: &str,
    ) -> impl Future<Output = Option<SessionToken>> + Send {
        self.0.claims.lock().unwrap().push(claims.clone());
        std::future::ready(SessionToken::parse("eyJhbGciOiJFUzI1NiJ9.signed-token.c2ln").ok())
    }

    fn attested(&self, attestation: &[u8], _: &[u8; 32]) -> Option<Attested> {
        self.0.attested.lock().unwrap().get(attestation).cloned()
    }

    fn reports(&self) -> Option<Vec<DirectoryReport>> {
        Some(self.0.reports.lock().unwrap().clone())
    }

    fn stopped(&self) -> Option<Vec<Vec<u8>>> {
        let stopped = self.0.stopped.lock().unwrap();
        Some(stopped.iter().map(|key| key.to_vec()).collect())
    }

    fn watched(&self) -> bool {
        !self.0.unwatched.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// A security key.
pub(crate) struct Key {
    pair: EcdsaKeyPair,
    pub(crate) id: Vec<u8>,
}

static COUNTED: AtomicU32 = AtomicU32::new(1);

impl Key {
    pub(crate) fn new(id: &str) -> Self {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
        Self {
            pair,
            id: id.as_bytes().to_vec(),
        }
    }

    pub(crate) fn public(&self) -> Vec<u8> {
        self.pair.public_key().as_ref().to_vec()
    }

    pub(crate) fn thumbprint(&self) -> [u8; 32] {
        *PersonKey::new(&self.public())
            .unwrap()
            .thumbprint()
            .as_bytes()
    }

    /// The answer to a challenge, as the browser gives it from this origin with these marks.
    pub(crate) fn sign(
        &self,
        challenge: &[u8],
        nonce: &[u8],
        origin: &str,
        marks: u8,
    ) -> StaffSignature {
        let client = format!(
            r#"{{"type":"webauthn.get","challenge":"{}","origin":"{origin}","crossOrigin":false}}"#,
            url(challenge)
        );
        let data = [
            Hash::of(PARTY.as_bytes()).as_bytes().as_slice(),
            &[marks],
            // A security key counts up at every use.
            &COUNTED.fetch_add(1, Ordering::SeqCst).to_be_bytes(),
        ]
        .concat();
        let signed = [data.as_slice(), Hash::of(client.as_bytes()).as_bytes()].concat();
        let proof = self.pair.sign(&SystemRandom::new(), &signed).unwrap();
        StaffSignature {
            credential_id: base64(&self.id),
            nonce: base64(nonce),
            authenticator_data: base64(&data),
            client_data_json: base64(client.as_bytes()),
            signature: base64(proof.as_ref()),
        }
    }

    /// The signature over a content of staff.
    pub(crate) fn approve(&self, content: &StaffContent) -> StaffSignature {
        let nonce = [7_u8; 32];
        let challenge = content.challenge(&nonce).unwrap();
        self.sign(challenge.as_bytes(), &nonce, PORTAL, 0x05)
    }
}

pub(crate) fn base64(bytes: &[u8]) -> Base64 {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        word[1..=chunk.len()].copy_from_slice(chunk);
        let number = u32::from_be_bytes(word);
        for (place, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            let sign = SIGNS[((number >> shift) & 63) as usize];
            out.push(if place <= chunk.len() {
                sign.into()
            } else {
                '='
            });
        }
    }
    Base64::parse(&out).unwrap()
}

pub(crate) fn bytes(text: &Base64) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut bits, mut held) = (0_u32, 0);
    for sign in text.as_str().trim_end_matches('=').bytes() {
        let value = match sign {
            b'A'..=b'Z' => sign - b'A',
            b'a'..=b'z' => sign - b'a' + 26,
            b'0'..=b'9' => sign - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        bits = (bits << 6) | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push(u8::try_from((bits >> held) & 0xff).unwrap());
            bits &= (1 << held) - 1;
        }
    }
    out
}

pub(crate) fn url(bytes: &[u8]) -> String {
    let text = base64(bytes);
    text.as_str()
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

/// A personal value as the module seals it under the key of the test.
fn sealed(person: StaffId, column: &str) -> String {
    sealed_text(person.to_bytes(), column, column)
}

/// A value sealed for one row and column, in hex.
pub(crate) fn sealed_text(row: [u8; 16], column: &str, clear: &str) -> String {
    let key = RandomizedNonceKey::new(&AES_256_GCM, &[9; 32]).unwrap();
    let place = [row.as_slice(), column.as_bytes()].concat();
    let mut text = clear.as_bytes().to_vec();
    let nonce = key
        .seal_in_place_append_tag(Aad::from(place), &mut text)
        .unwrap();
    hex(&[nonce.as_ref().as_slice(), &text].concat())
}

pub(crate) fn uuid(row: u128) -> String {
    let hex = format!("{row:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// An active person with two keys, as the schema's owner can make one.
pub(crate) struct Person {
    pub(crate) id: StaffId,
    pub(crate) keys: [Key; 2],
}

pub(crate) struct World {
    cell: CellId,
    releasers: std::sync::OnceLock<(Person, Person)>,
    pub(crate) db: TestDb,
    pub(crate) parts: Arc<Parts>,
    pub(crate) module: StaffModule<Around>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: SeededRandom,
    /// Statements that wait to be run together.
    held: Mutex<Option<Vec<String>>>,
}

/// Why a change in the transaction of a request was not made.
#[derive(Debug)]
#[allow(dead_code, reason = "read as text")]
pub(crate) enum Failed {
    Refused(Refusal<StaffError>),
    Database(DbError),
}

impl From<DbError> for Failed {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

/// Runs a writing operation in a transaction that only an answer commits, as the door does.
macro_rules! change {
    ($world:expr, $method:ident, $admitted:expr, $request:expr) => {{
        use staff::StaffApi as _;
        let module = $world.module.clone();
        let shared = std::sync::Arc::new(($admitted, $request));
        let mut context = $world.context();
        context
            .transaction_boxed(kit_db::Cause::operation("staff.SuspendPerson"), move |tx| {
                let (module, shared) = (module.clone(), std::sync::Arc::clone(&shared));
                Box::pin(async move {
                    let answer = module.$method(tx, &shared.0, shared.1.clone()).await;
                    answer.map_err($crate::world::Failed::Refused)
                })
            })
            .await
    }};
}
pub(crate) use change;

/// The refusal of a failed change, as text.
pub(crate) fn why<T: core::fmt::Debug>(done: Result<T, Failed>) -> String {
    format!("{:?}", done.unwrap_err())
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(staff::MIGRATIONS).await;
        let parts = Arc::new(Parts::default());
        let clock = Arc::new(FixedClock::new(kit_ids::SystemClock.now()));
        let random = SeededRandom::new(1);
        let cell = CellId::new(&*clock, &random);
        let trust = Trust {
            cell,
            relying_party: PARTY.to_owned(),
            portal: PORTAL.to_owned(),
            console: "https://console.wallet.example".to_owned(),
            models: vec![MODEL.to_owned(), "model-two".to_owned()],
        };
        let module = StaffModule::new(
            Around(Arc::clone(&parts)),
            Secrets::new(&[9; 32]).unwrap(),
            trust,
            (
                Arc::clone(&clock) as Arc<dyn Clock>,
                Arc::new(SeededRandom::new(2)),
            ),
        );
        *parts.settings.lock().unwrap() = Some(Loaded {
            version: None,
            read_at: clock.now(),
        });
        let database = db.open("staff", kit_testdb::LIMITS);
        let mut context = kit_testdb::context(&database, "stf_1");
        let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
        let none = kit_flow::Boundaries::default();
        let public = key.public_key().as_ref();
        staff::add_token_key(&mut context, &none, "staff-1", public)
            .await
            .unwrap();
        let home = kit_request::Home {
            cell: kit_ids::CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
            env: proofs::Env::Test,
            part: kit_request::Part::Own("staff", kit_contract::Module::Staff),
        };
        let sign = |_: &[u8]| Some(vec![0; 64]);
        let listed = staff::publish_list(&mut context, &none, home, &sign).await;
        assert_eq!(listed, Ok(Some(1)));
        // The key has been known for longer than identity.keyOverlap (`IDN-051`).
        let _ = db.ask(
            "ALTER TABLE staff.token_key DISABLE TRIGGER USER; \
             UPDATE staff.token_key SET listed_at = listed_at - interval '8 days'; \
             ALTER TABLE staff.token_key ENABLE TRIGGER USER; \
             ALTER TABLE staff.token_key ENABLE ALWAYS TRIGGER guard",
        );
        Self {
            cell,
            releasers: std::sync::OnceLock::new(),
            db,
            parts,
            module,
            clock,
            random,
            held: Mutex::new(None),
        }
    }

    /// The time of the module this many seconds ago.
    pub(crate) fn clock_back(&self, seconds: i64) -> Instant {
        let now = self.clock.now().unix_millis();
        Instant::from_unix_millis(now - seconds * 1000).unwrap()
    }

    pub(crate) fn cell(&self) -> CellId {
        self.cell
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("staff", "stf_1")
    }

    pub(crate) fn arrange(&self, statement: &str) {
        if let Some(held) = self.held.lock().unwrap().as_mut() {
            held.push(statement.to_owned());
            return;
        }
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'staff.SuspendPerson', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        self.db
            .psql("postgres", &["BEGIN", cause, statement, "COMMIT"])
            .unwrap();
    }

    /// Runs what `work` arranges in one transaction, which is quicker than one for each.
    pub(crate) fn at_once<T>(&self, work: impl FnOnce() -> T) -> T {
        *self.held.lock().unwrap() = Some(Vec::new());
        let done = work();
        let held = self.held.lock().unwrap().take().unwrap();
        self.arrange(&held.join("; "));
        done
    }

    /// An active access administrator.
    pub(crate) fn person(&self, name: &str) -> Person {
        let person = self.member(name);
        self.grant(person.id, "access_admin", &ADMIN);
        person
    }

    /// An active person of the cell without any right.
    pub(crate) fn member(&self, name: &str) -> Person {
        self.member_of(name, staff::StaffGroup::Cell)
    }

    pub(crate) fn member_of(&self, name: &str, group: staff::StaffGroup) -> Person {
        let id = StaffId::new(&*self.clock, &self.random);
        self.seated(id, name, group)
    }

    /// The same with an ID that the test names.
    pub(crate) fn seated(&self, id: StaffId, name: &str, group: staff::StaffGroup) -> Person {
        let group = group.code();
        let row = uuid(u128::from_be_bytes(id.to_bytes()));
        self.arrange(&format!(
            "INSERT INTO staff.person (id, name_sealed, work_email_sealed, work_phone_sealed, \
             unit, place, person_group, directory_ref, state, invited_by, invited_with) VALUES \
             ('{row}', '\\x{}', '\\x{}', '\\x{}', 'u', 'p', '{group}', '{name}', 'invited', \
             gen_random_uuid(), gen_random_uuid())",
            sealed(id, "name"),
            sealed(id, "work_email"),
            sealed(id, "work_phone"),
        ));
        let keys = [1, 2].map(|n| Key::new(&format!("{name}-{n}")));
        for key in &keys {
            self.arrange(&format!(
                "INSERT INTO staff.credential (id, person_id, credential_id, public_key, \
                 thumbprint, model, kind, state, approved_by) VALUES ('{}', \
                 '{row}', '\\x{}', '\\x{}', '\\x{}', '{MODEL}', 'security_key', 'active', \
                 gen_random_uuid())",
                uuid(u128::from_be_bytes(
                    CredentialId::new(&*self.clock, &self.random).to_bytes()
                )),
                hex(&key.id),
                hex(&key.public()),
                hex(&key.thumbprint()),
            ));
        }
        self.arrange(&format!(
            "UPDATE staff.person SET state = 'active' WHERE id = '{row}'"
        ));
        Person { id, keys }
    }

    /// A role with these rights, assigned to the person as a change with signatures would.
    pub(crate) fn grant(&self, person: StaffId, role: &str, rights: &[&str]) {
        let row = uuid(u128::from_be_bytes(person.to_bytes()));
        let list = rights.join(",");
        self.arrange(&format!(
            "INSERT INTO staff.role (code, rights, change_id) VALUES ('{role}', '{{{list}}}', \
             gen_random_uuid()) ON CONFLICT (code) DO NOTHING"
        ));
        self.arrange(&format!(
            "WITH made AS (INSERT INTO staff.assignment (id, person_id, role_code, rights, units, \
             places, from_date, until_date, change_id) VALUES (gen_random_uuid(), '{row}', \
             '{role}', '{{{list}}}', '{{}}', '{{}}', current_date - 1, current_date + 100, \
             gen_random_uuid()) RETURNING id) INSERT INTO staff.assignment_right (assignment_id, \
             person_id, right_name) SELECT made.id, '{row}', unnest('{{{list}}}'::text[]) FROM made"
        ));
    }

    /// A version of the settings with the signatures of these keys.
    pub(crate) fn version(
        number: u64,
        values: &[(&str, &str)],
        signers: &[&Key],
    ) -> SettingsVersion {
        let mut sorted: Vec<_> = values.to_vec();
        sorted.sort_unstable();
        let mut body = String::new();
        for (key, value) in sorted {
            writeln!(body, "{key}={value}").unwrap();
        }
        let at = |millis| proofs::Instant::from_millis(millis).unwrap();
        let content = StaffContent {
            kind: StaffKind::Config,
            op: Word::read("staff.settings").unwrap(),
            reference: Word::read(&format!("staff.settings:{number}")).unwrap(),
            digest: Hash::of(body.as_bytes()),
            effect: Effect::Neutral,
            amount: None,
            currency: None,
            to: None,
            not_before: at(0),
            expires: at(4_000_000_000_000),
        };
        SettingsVersion {
            number,
            values: values
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            content: content.write().unwrap().into_bytes(),
            signatures: signers.iter().map(|key| key.approve(&content)).collect(),
        }
    }

    /// The same version, signed for a time that is over.
    pub(crate) fn expired(mut version: SettingsVersion, signers: &[&Key]) -> SettingsVersion {
        let mut content = StaffContent::read(&version.content).unwrap();
        content.expires = proofs::Instant::from_millis(1000).unwrap();
        version.signatures = signers.iter().map(|key| key.approve(&content)).collect();
        version.content = content.write().unwrap().into_bytes();
        version
    }

    pub(crate) fn publish(&self, version: SettingsVersion, read_at: Instant) {
        *self.parts.settings.lock().unwrap() = Some(Loaded {
            version: Some(version),
            read_at,
        });
    }

    /// Two persons who hold the rights to release settings, made when first needed.
    pub(crate) fn releasers(&self) -> &(Person, Person) {
        self.releasers.get_or_init(|| {
            let (editor, approver) = (self.member("editor"), self.member("approver"));
            self.grant(editor.id, "config_editor", &["wallet.config.edit"]);
            self.grant(approver.id, "config_approver", &["wallet.config.approve"]);
            (editor, approver)
        })
    }

    pub(crate) fn releasing_keys(&self) -> [&Key; 2] {
        let (editor, approver) = self.releasers();
        [&editor.keys[0], &approver.keys[0]]
    }

    /// The institution does not require managed computers: the signed version that opens the
    /// sign-in in a test.
    pub(crate) fn without_computers(&self, number: u64, more: &[(&str, &str)]) {
        let mut values = vec![("staff.managedComputers", "optional")];
        values.extend_from_slice(more);
        let signers = self.releasing_keys();
        self.publish(Self::version(number, &values, &signers), self.clock.now());
    }

    fn call(&self, principal: Principal) -> Call {
        let later = Instant::from_unix_millis(self.clock.now().unix_millis() + 60_000).unwrap();
        let mut key = [0_u8; 16];
        kit_ids::Random::fill(&self.random, &mut key);
        Call::new(principal, later)
            .with_key(UuidText::parse(&uuid(u128::from_be_bytes(key))).unwrap())
    }

    /// A request of a person of the staff who holds the right, alone or with a second person.
    pub(crate) fn by<O: Declared>(&self, who: StaffId, second: Option<StaffId>) -> Admitted<O> {
        let cell = CellId::new(&*self.clock, &self.random);
        let rights = O::OPERATION.of_staff().map(|n| Code::parse(n).unwrap());
        let mut signed = Signed::proven(who, rights);
        if let Some(second) = second {
            signed = signed.proven_twice(second).unwrap();
        }
        signed = signed.with_reason(PersonalText::new("a reason".to_owned()));
        Admitted::check(&self.call(Principal::staff(cell, signed))).unwrap()
    }

    pub(crate) fn unwatched(&self, unwatched: bool) {
        let order = std::sync::atomic::Ordering::SeqCst;
        self.parts.unwatched.store(unwatched, order);
    }

    pub(crate) fn by_system<O: Declared>(&self) -> Admitted<O> {
        let ask = kit_contract::testing::Ask::new(O::OPERATION, kit_contract::Caller::System);
        let mut key = [0_u8; 16];
        kit_ids::Random::fill(&self.random, &mut key);
        let key = UuidText::parse(&uuid(u128::from_be_bytes(key))).unwrap();
        Admitted::check(&ask.unwrap().call().unwrap().with_key(key)).unwrap()
    }

    pub(crate) fn cause() -> Cause {
        Cause::operation("staff.InvitePerson")
    }

    pub(crate) fn public<O: Declared>(&self) -> Admitted<O> {
        let cell = CellId::new(&*self.clock, &self.random);
        Admitted::check(&self.call(Principal::public(cell, Channel::Ops))).unwrap()
    }
}
