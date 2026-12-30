// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The service with everything around it: clock, key service, guard, phones and gateway.

use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use proofs::{
    Algorithm, Binding, Channel, Content, Entry as Act, Env, Hash, Instant, Language, PartyId,
    PhoneAdd, PinPurpose, PinWay, Reference, Shown, SignedBytes, Statement, Tolerance, UssdInput,
    Word, content,
};
use tokio_postgres::NoTls;
use wallet_pin::{
    CallKey, CheckPin, Entry, EnvelopeKey, GetNumber, Maker, Part, Personal, PinError, PinService,
    SetPin, Setup, WebPlace, WebPlaces,
};

use crate::db::Db;
use crate::keys::{ENVELOPE_KEY, PROOF_KEY, TestKeys, VERIFIER_KEY};
pub use crate::parts::{Clock, Phone, Signer, TestGuard};
use crate::seal::Sheet;

pub const CELL: &str = "cel_01jv0000000000000000000000";
pub const SERVICE: &str = "spiffe://cel_01jv0000000000000000000000.test/pin";
pub const GATEWAY: &str = "spiffe://cel_01jv0000000000000000000000.test/ussd-gateway";
pub const WATCH: &str = "spiffe://cel_01jv0000000000000000000000.test/watch";
pub const CUSTODIANS: &str = "key-ceremony";
/// Every PIN that a test types. None of them may be found anywhere.
pub const PINS: [&str; 5] = ["739214", "582937", "904816", "615283", "837461"];
pub const START: u64 = 1_800_000_000_000;

pub fn w<W: Word>(text: &str) -> W {
    W::read(text).unwrap_or_else(|_| panic!("{text}"))
}

pub fn party(number: u32) -> PartyId {
    w(&format!("pty_01jv{number:022}"))
}

pub type Service = PinService<TestKeys, TestGuard, Clock>;

/// What a person typed and saw, before it is sealed.
pub struct Typed {
    pub content: Content,
    pub bytes: Vec<u8>,
    pub shown: Vec<u8>,
    pub sheet: Sheet,
}

pub struct World {
    pub db: Db,
    pub clock: Clock,
    pub keys: TestKeys,
    pub guard: TestGuard,
    pub service: Arc<Service>,
    /// A second instance on the same database.
    pub other: Arc<Service>,
    pub gateway: Signer,
    pub watch: Signer,
    pub custodians: [Signer; 2],
}

pub fn places() -> WebPlaces {
    let place = |name: &str| WebPlace {
        origin: format!("https://{name}.example"),
        rp_id: format!("{name}.example"),
    };
    WebPlaces {
        portal: place("portal"),
        console: place("console"),
    }
}

impl World {
    pub async fn new() -> Self {
        Self::at(START).await
    }

    /// A world whose clock begins at this moment.
    pub async fn at(start: u64) -> Self {
        let db = Db::new().await;
        let clock = Clock {
            millis: Arc::new(AtomicU64::new(start)),
            drawn: Arc::default(),
        };
        let keys = TestKeys::new();
        let guard = TestGuard::default();
        let gateway = Signer::new("gateway-1", GATEWAY);
        let watch = Signer::new("watch-1", WATCH);
        let custodians = [
            Signer::new("custodian-1", CUSTODIANS),
            Signer::new("custodian-2", CUSTODIANS),
        ];
        let build = || {
            let part = |name: &str, signers: &[&Signer]| Part {
                name: w(name),
                keys: signers.iter().map(|signer| signer.part_key()).collect(),
            };
            let setup = Setup {
                cell: w(CELL),
                env: Env::Test,
                name: w(SERVICE),
                readers: vec![w("identity"), w("guard")],
                envelope_keys: vec![EnvelopeKey {
                    kid: w(ENVELOPE_KEY),
                    public: keys.0.envelope_public,
                    document: b"envelope key 1".to_vec(),
                    from: Instant::from_millis(start - 24 * 3_600_000).unwrap(),
                    until: Instant::from_millis(start + 400 * 24 * 3_600_000).unwrap(),
                }],
                verifier_key: w(VERIFIER_KEY),
                proof_key: w(PROOF_KEY),
                gateway: part(GATEWAY, &[&gateway]),
                watch: part(WATCH, &[&watch]),
                custodians: part(CUSTODIANS, &[&custodians[0], &custodians[1]]),
                places: places(),
                tolerance: Tolerance::default(),
                comparisons: 4,
            };
            let config = crate::db::config(db.port, "wallet_pin", &db.name);
            let pool = wallet_pin::pool(config, NoTls, 12).unwrap();
            let service = PinService::new(pool, keys.clone(), guard.clone(), clock.clone(), setup);
            Arc::new(service.unwrap())
        };
        let (service, other) = (build(), build());
        Self {
            service,
            other,
            db,
            clock,
            keys,
            guard,
            gateway,
            watch,
            custodians,
        }
    }

    pub fn call_key(&self) -> CallKey {
        CallKey::read(&format!(
            "00000000-0000-4000-8000-{:012}",
            self.clock.draw()
        ))
        .unwrap()
    }

    pub fn session(&self) -> Reference {
        w(&format!("ses_01jv{:022}", self.clock.draw()))
    }

    /// The reference of a registration: only there an enrolment names the first entry of a PIN.
    pub fn registration(&self) -> Reference {
        w(&format!("app_01jv{:022}", self.clock.draw()))
    }

    pub fn content(&self, act: &Act, reference: &Reference) -> Content {
        let binding = Binding {
            reference: reference.clone(),
            until: self.clock.at(60_000),
        };
        content(act, &binding, Channel::App).unwrap()
    }

    pub fn shown(&self) -> Vec<u8> {
        let shown = Shown {
            release: w("release-1"),
            language: w::<Language>("en"),
            lines: Hash::of(b"the lines"),
        };
        shown.write().unwrap().into_bytes()
    }

    /// Takes a number for these bytes and writes the sheet that would be sealed.
    pub async fn typed_bytes(
        &self,
        party: &PartyId,
        (content, bytes): (Content, Vec<u8>),
        pin: &str,
        device: &str,
    ) -> Typed {
        let shown = self.shown();
        let signed_hash = SignedBytes::new(&w(CELL), &bytes, &shown).hash();
        let purpose = content.act().purpose();
        let call = GetNumber {
            party: Some(party.clone()),
            purpose,
            signed_hash,
        };
        let number = self.service.get_number(&call).await.unwrap().number;
        let sheet = Sheet {
            v: "1".into(),
            kid: ENVELOPE_KEY.into(),
            cell: CELL.into(),
            env: "test".into(),
            pin: pin.into(),
            purpose: purpose.write(),
            sh: signed_hash,
            party: party.write(),
            device: device.into(),
            nonce: number,
            time: self.clock.now().write(),
        };
        Typed {
            content,
            bytes,
            shown,
            sheet,
        }
    }

    pub async fn typed(&self, party: &PartyId, content: Content, pin: &str, device: &str) -> Typed {
        let bytes = content.write().unwrap().into_bytes();
        self.typed_bytes(party, (content, bytes), pin, device).await
    }

    pub fn entry(&self, typed: &Typed, maker: Maker) -> Entry {
        Entry {
            maker,
            envelope: typed.sheet.seal(&self.keys.0.envelope_public),
            content: typed.bytes.clone(),
            shown: typed.shown.clone(),
        }
    }

    /// The statement of the gateway that it sealed this envelope in this session.
    pub fn secret_seen(&self, session: &str, envelope: &[u8]) -> String {
        let body = UssdInput::secret(w(session), envelope);
        let jti = format!("input-{}", self.clock.draw());
        let statement = self.gateway.statement(&self.clock, &jti, 60_000, &body);
        statement.as_str().to_owned()
    }

    /// A check of the PIN from a phone, for a sign-in.
    pub async fn check(&self, party: &PartyId, phone: &Phone, pin: &str) -> CheckPin {
        let content = self.content(&Act::SignIn, &self.session());
        let typed = self
            .typed(party, content, pin, &phone.thumbprint().write())
            .await;
        CheckPin {
            party: party.clone(),
            purpose: PinPurpose::SignIn,
            entry: self.entry(&typed, phone.maker()),
            approval: None,
            proofs: Vec::new(),
        }
    }

    pub async fn guess(
        &self,
        party: &PartyId,
        phone: &Phone,
        pin: &str,
    ) -> Result<String, PinError> {
        let call = self.check(party, phone, pin).await;
        self.service.check_pin(&self.call_key(), &call).await
    }

    /// The entries of a new PIN from a phone; the second confirms the phone if `adds`.
    pub async fn new_pin(
        &self,
        party: &PartyId,
        phone: &Phone,
        (first, second): (&str, &str),
        (present, adds): (Option<&str>, bool),
        reference: &Reference,
    ) -> SetPin {
        let device = phone.thumbprint().write();
        let content = self.content(&Act::PinNew, reference);
        let typed = self.typed(party, content, first, &device).await;
        let first = self.entry(&typed, phone.maker());
        let envelope = Hash::of(&first.envelope);
        let typed = if adds {
            let facts = PhoneAdd {
                model: w("Model 1"),
                phone_key: phone.thumbprint(),
                approval_key: None,
                first_envelope: Some(envelope),
            };
            let binding = Binding {
                reference: reference.clone(),
                until: self.clock.at(60_000),
            };
            let content = proofs::content(&facts, &binding, Channel::App).unwrap();
            let bytes = content.write().unwrap().into_bytes();
            self.typed_bytes(party, (content, bytes), second, &device)
                .await
        } else {
            let content = self.content(&Act::PinAgain(envelope), reference);
            self.typed(party, content, second, &device).await
        };
        let second = self.entry(&typed, phone.maker());
        let present = match present {
            Some(pin) => {
                let content = self.content(&Act::PinPresent(envelope), reference);
                let typed = self.typed(party, content, pin, &device).await;
                Some(self.entry(&typed, phone.maker()))
            }
            None => None,
        };
        SetPin {
            party: party.clone(),
            first,
            second,
            present,
            approval: None,
            proofs: Vec::new(),
            personal: Personal::default(),
        }
    }

    /// Sets the first PIN of a person and notes the phone.
    pub async fn register(&self, party: &PartyId, phone: &Phone, pin: &str) {
        let reference = self.registration();
        let call = self
            .new_pin(party, phone, (pin, pin), (None, true), &reference)
            .await;
        self.service.set_pin(&self.call_key(), &call).await.unwrap();
    }

    pub async fn tries(&self, party: &PartyId) -> i64 {
        let query = format!(
            "SELECT tries::bigint FROM pin.verifier WHERE party_id = '{}'",
            party.write()
        );
        self.db.count(&query).await
    }

    /// Looks for every PIN in all rows, as text and as the bytes of that text.
    pub fn assert_no_pin(&self) {
        let dump = self.db.dump();
        assert!(dump.contains("INSERT INTO pin."), "nothing was dumped");
        for pin in PINS {
            let as_bytes: String = pin.bytes().map(|byte| format!("{byte:02x}")).collect();
            let alone = dump.match_indices(pin).any(|(place, _)| {
                let before = dump[..place].chars().next_back();
                let after = dump[place + pin.len()..].chars().next();
                [before, after]
                    .into_iter()
                    .flatten()
                    .all(|near| !near.is_ascii_alphanumeric())
            });
            assert!(
                !alone && !dump.contains(&as_bytes),
                "a PIN is in the database"
            );
        }
    }
}

impl World {
    /// Checks a PIN proof as `identity` does and returns when and how the PIN was set.
    pub fn proof(&self, text: &str) -> (PartyId, Instant, PinWay) {
        let public = &self.keys.0.proof_public;
        let registered = proofs::Key::new::<proofs::PinProof>(
            w(PROOF_KEY),
            Algorithm::Es256,
            w(SERVICE),
            w(CELL),
            Env::Test,
            public,
        );
        let keys = proofs::Keys::new(vec![registered.unwrap()]).unwrap();
        let expected = proofs::Expected {
            issuer: SERVICE,
            audience: "identity",
            cell: &w(CELL),
            env: Env::Test,
            now: self.clock.now(),
            tolerance: Tolerance::default(),
        };
        let statement = Statement::received(text.to_owned())
            .verify::<proofs::PinProof>(&expected, &keys)
            .unwrap();
        let usage = statement.entry().entered();
        let statement = statement.use_once(usage).unwrap();
        let body = statement.body();
        (body.subject.clone(), body.set_at, body.set_by)
    }
}
