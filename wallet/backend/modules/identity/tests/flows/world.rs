// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database, the sign-in over it and doubles of the parts outside.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use identity::{Outside, Secrets, Settings, SignIn, Sim, TokenClaims, Trust, op};
use kit_contract::testing::admitted;
use kit_contract::{Admitted, Caller, Declared, EntityRef, PersonalText, SessionToken};
use kit_db::{Context, Database, DbError};
use kit_ids::SessionId;
use kit_ids::{ApprovalId, Clock, DeviceId, FixedClock, Instant, PartyId, SeededRandom};
use kit_testdb::TestDb;
use pin_fake::PinFake;
use proofs::{PersonKey, Release, Shown, Word};
use tokio::sync::Notify;

pub(crate) const ORIGIN: &str = "https://portal.example";
pub(crate) const SITE: &str = "portal.example";
pub(crate) const PARTY: &str = "pty_01jv000000e00800000000000a";
pub(crate) const DEVICE: &str = "dev_01m8qedc00e008000000000001";
pub(crate) const FACE: &[u8] = b"face-statement";
pub(crate) const CELL: &str = "cel_01jv000000e00800000000000c";

/// No stop order, everything works.
pub(crate) const CLEAR: identity::StopState = identity::StopState {
    stopped: identity::Stopped::No,
    level: identity::ServiceLevel::Normal,
};

/// What the parts outside answer, and what they were told.
#[derive(Default)]
pub(crate) struct Answers {
    /// What the stop orders say; `None` is no answer.
    pub(crate) stops: Mutex<Option<identity::StopState>>,
    pub(crate) sim: Mutex<Option<Sim>>,
    pub(crate) risk: Mutex<Option<&'static str>>,
    /// While set, `risk` answers only after this time.
    pub(crate) risk_late: Mutex<Option<core::time::Duration>>,
    /// What `risk` was asked.
    pub(crate) asked: Mutex<Vec<identity::RiskQuestion>>,
    /// The question for `risk` that the declarations name.
    pub(crate) question: Mutex<Option<identity::RiskMoment>>,
    pub(crate) no_token: Mutex<bool>,
    pub(crate) codes: Mutex<Vec<String>>,
    /// What the guard was given to enter.
    pub(crate) enrolled: Mutex<Vec<identity::KeyEnrolment>>,
    /// The persons of the staff who are the person asked about or a relative; `None` where
    /// that is not known.
    pub(crate) related: Mutex<Option<Vec<kit_ids::StaffId>>>,
    pub(crate) tokens: AtomicUsize,
    /// Each sign-in that is built gets its own random source.
    pub(crate) built: std::sync::atomic::AtomicU64,
    /// The person behind the first number.
    pub(crate) person: Mutex<String>,
    /// How often somebody was looked up.
    pub(crate) lookups: AtomicUsize,
    /// Whether the face check finds a match.
    pub(crate) face: Mutex<bool>,
    /// What the guard says to the end of a key, and the keys it has ended.
    pub(crate) guard_ends: Mutex<Option<bool>>,
    pub(crate) ended_keys: Mutex<Vec<String>>,
    /// A receiver that its owner does not know.
    pub(crate) no_receiver: Mutex<Option<String>>,
    /// The physical phone that the platform names.
    pub(crate) platform: Mutex<Option<String>>,
    /// What `party` says to a right, in order; then it says nothing.
    pub(crate) rights: Mutex<Vec<bool>>,
    /// The key "token-1" of this world.
    pub(crate) token_key: std::sync::OnceLock<PhoneKey>,
    /// The name of the key of the last token.
    pub(crate) signer: Mutex<String>,
    /// The claims of the last token.
    pub(crate) claims: Mutex<Option<TokenClaims>>,
    /// The numbers handed to `party`.
    pub(crate) numbers: Mutex<Vec<String>>,
    /// What the PIN service says of the PIN; `active` when unset.
    pub(crate) pin_says: Mutex<Option<identity::IdentityPinState>>,
    /// While set, the PIN service says nothing.
    pub(crate) pin_silent: Mutex<bool>,
    /// The evidence that is stored with an approval.
    pub(crate) evidence: Mutex<Option<Vec<u8>>>,
    /// The bank's own sign-in; `None` where `identity.mode` is `own`.
    pub(crate) bank: Mutex<Option<Arc<crate::bank::FakeBank>>>,
    /// While set, the bank answers only after a minute.
    pub(crate) bank_silent: Mutex<bool>,
    /// What `reach` says to USSD.
    pub(crate) ussd: Mutex<Option<bool>>,
    /// The key of the USSD gateway.
    pub(crate) gateway: std::sync::OnceLock<PhoneKey>,
    /// While set, no browser can be named.
    pub(crate) no_browser: Mutex<bool>,
    /// The thumbprint of the browser key whose signature the request layer has checked.
    pub(crate) browser_key: Mutex<Option<String>>,
    /// While set, the attestation of a passkey cannot be read.
    /// While set, a token waits between these two signals.
    pub(crate) held: Mutex<Option<Arc<Held>>>,
}

/// The signals of a token that waits.
#[derive(Default)]
pub(crate) struct Held {
    pub(crate) asked: Notify,
    pub(crate) go: Notify,
}

pub(crate) struct Double(pub(crate) Arc<Answers>);

impl Outside for Double {
    async fn stops(&self, _: Option<PartyId>, _: Option<&str>) -> Option<identity::StopState> {
        *self.0.stops.lock().unwrap()
    }

    async fn ussd_access(&self, _: PartyId) -> Option<bool> {
        *self.0.ussd.lock().unwrap()
    }

    async fn browser_of(&self, _: SessionId) -> Option<identity::Browser> {
        (!*self.0.no_browser.lock().unwrap()).then(|| identity::Browser {
            name: PersonalText::new("A browser".to_owned()),
            place: PersonalText::new("A town".to_owned()),
        })
    }

    async fn person_of(&self, _: &PersonalText) -> Option<PartyId> {
        self.0.lookups.fetch_add(1, Ordering::SeqCst);
        let person = self.0.person.lock().unwrap().clone();
        PartyId::parse(&person).ok()
    }

    async fn related_to(&self, staff: kit_ids::StaffId, _: PartyId) -> Option<bool> {
        let related = self.0.related.lock().unwrap().clone();
        related.map(|list| list.contains(&staff))
    }

    async fn masked_name(&self, _: PartyId) -> Option<PersonalText> {
        Some(PersonalText::new("A*** B***".to_owned()))
    }

    async fn attested(&self, _: &[u8], _: &[u8]) -> Option<bool> {
        Some(true)
    }

    async fn face(&self, _: &PersonalText, _: &str) -> Option<Vec<u8>> {
        self.0.face.lock().unwrap().then(|| FACE.to_vec())
    }

    async fn pin_state(&self, _: PartyId) -> Option<identity::IdentityPinState> {
        if *self.0.pin_silent.lock().unwrap() {
            return None;
        }
        let said = *self.0.pin_says.lock().unwrap();
        Some(said.unwrap_or(identity::IdentityPinState::Active))
    }

    async fn sim(&self, _: &PersonalText) -> Option<Sim> {
        *self.0.sim.lock().unwrap()
    }

    async fn send_code(
        &self,
        _: &PersonalText,
        code: &str,
        _: identity::IdentityCodePurpose,
    ) -> Option<()> {
        self.0.codes.lock().unwrap().push(code.to_owned());
        Some(())
    }

    async fn decide(&self, question: &identity::RiskQuestion) -> Option<String> {
        self.0.asked.lock().unwrap().push(question.clone());
        let late = *self.0.risk_late.lock().unwrap();
        if let Some(late) = late {
            tokio::time::sleep(late).await;
        }
        self.0.risk.lock().unwrap().map(str::to_owned)
    }

    async fn token(&self, claims: &TokenClaims, signer: &str) -> Option<SessionToken> {
        signer.clone_into(&mut self.0.signer.lock().unwrap());
        *self.0.claims.lock().unwrap() = Some(claims.clone());
        let held = self.0.held.lock().unwrap().clone();
        if let Some(held) = held {
            held.asked.notify_one();
            held.go.notified().await;
        }
        if *self.0.no_token.lock().unwrap() {
            return None;
        }
        self.0.tokens.fetch_add(1, Ordering::SeqCst);
        Some(SessionToken::parse("eyJhbGciOiJFUzI1NiJ9.eyJzIjoxfQ.c2ln").unwrap())
    }

    async fn register_key(
        &self,
        _: PartyId,
        _: DeviceId,
        given: &identity::KeyEnrolment,
    ) -> Option<bool> {
        self.0.enrolled.lock().unwrap().push(given.clone());
        Some(true)
    }

    async fn declared(
        &self,
        operation: &str,
        _: &[u8],
        binding: &proofs::Binding,
    ) -> Option<identity::Declaration> {
        let question = *self.0.question.lock().unwrap();
        crate::phone::declaration(operation, binding).map(|(content, level)| {
            identity::Declaration {
                content,
                level,
                question,
            }
        })
    }

    async fn end_key(&self, _: PartyId, _: DeviceId, thumbprint: &str) -> Option<bool> {
        let answer = *self.0.guard_ends.lock().unwrap();
        if answer == Some(true) {
            self.0
                .ended_keys
                .lock()
                .unwrap()
                .push(thumbprint.to_owned());
        }
        answer
    }

    async fn receives(&self, who: &EntityRef) -> Option<bool> {
        let gone = self.0.no_receiver.lock().unwrap();
        Some(gone.as_deref() != Some(who.as_str()))
    }

    async fn platform_device(&self, _: &[u8]) -> Option<String> {
        self.0.platform.lock().unwrap().clone()
    }

    async fn check_right(
        &self,
        _: PartyId,
        _: identity::IdentityRole,
        _: &EntityRef,
    ) -> Option<bool> {
        let mut rights = self.0.rights.lock().unwrap();
        (!rights.is_empty()).then(|| rights.remove(0))
    }

    async fn change_phone(&self, _: PartyId, number: &PersonalText, _: &str) -> Option<Instant> {
        let _ = number;
        self.0.numbers.lock().unwrap().push("changed".to_owned());
        Some(kit_ids::Clock::now(&kit_ids::SystemClock))
    }

    async fn bank_token(&self, code: &str, verifier: &str) -> Option<PersonalText> {
        if *self.0.bank_silent.lock().unwrap() {
            tokio::time::sleep(core::time::Duration::from_secs(60)).await;
        }
        let bank = self.0.bank.lock().unwrap().clone()?;
        bank.answer(code, verifier).map(PersonalText::new)
    }

    async fn approval_evidence(&self, _: ApprovalId) -> Option<Vec<u8>> {
        self.0.evidence.lock().unwrap().clone()
    }
}

/// A key pair that stands for the secure hardware of a phone.
#[derive(Clone)]
pub(crate) struct PhoneKey(Arc<EcdsaKeyPair>);

impl PhoneKey {
    pub(crate) fn new() -> Self {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
        Self(Arc::new(pair))
    }

    pub(crate) fn public(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }

    pub(crate) fn thumbprint(&self) -> String {
        Word::write(&PersonKey::new(&self.public()).unwrap().thumbprint())
    }

    pub(crate) fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signature = self.0.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().to_vec()
    }
}

pub(crate) struct World<P = PinFake> {
    pub(crate) db: TestDb,
    pub(crate) database: Database,
    pub(crate) sign_in: SignIn<P, Double>,
    pub(crate) answers: Arc<Answers>,
    pub(crate) clock: Arc<FixedClock>,
    settings: Settings,
}

fn build<P>(
    pin: P,
    pin_keys: proofs::Keys,
    (answers, clock): (&Arc<Answers>, &Arc<FixedClock>),
    settings: Settings,
) -> SignIn<P, Double> {
    let release = Release {
        digest: Word::read("sha256:release-7").unwrap(),
        languages: vec![Word::read("en").unwrap()],
    };
    let gateway = answers.gateway.get_or_init(PhoneKey::new);
    let gateway = proofs::Key::new::<proofs::UssdInput>(
        Word::read("gw-1").unwrap(),
        proofs::Algorithm::Es256,
        Word::read("ussd").unwrap(),
        cell(),
        proofs::Env::Test,
        &gateway.public(),
    )
    .unwrap();
    let trust = Trust {
        cell: kit_ids::CellId::parse(CELL).unwrap(),
        env: proofs::Env::Test,
        pin_issuer: "pin".to_owned(),
        audience: "identity".to_owned(),
        pin_keys,
        releases: vec![release],
        watch_key: watch_public(),
        bank: answers
            .bank
            .lock()
            .unwrap()
            .as_ref()
            .map(crate::external::config),
        gateway: Some(identity::Gateway {
            issuer: "ussd".to_owned(),
            keys: proofs::Keys::new(vec![gateway]).unwrap(),
        }),
        web: Some(identity::Web {
            origin: ORIGIN.to_owned(),
            site: SITE.to_owned(),
        }),
    };
    SignIn::new(
        (pin, Double(answers.clone())),
        Secrets::new(&[1; 32], &[2; 32]).unwrap(),
        trust,
        settings,
        (
            clock.clone(),
            Arc::new(SeededRandom::new(
                7 + answers.built.fetch_add(1, Ordering::SeqCst),
            )),
        ),
    )
}

/// A request of a module that serves persons.
pub(crate) fn module<O: Declared>() -> Admitted<O> {
    admitted::<O>(Caller::System).unwrap()
}

pub(crate) fn public<O: Declared>() -> Admitted<O> {
    admitted::<O>(Caller::Public).unwrap()
}

impl World {
    pub(crate) async fn new() -> Self {
        Self::with(
            PinFake::samples("").unwrap(),
            proofs::Keys::new(Vec::new()).unwrap(),
        )
        .await
    }

    /// The same with this PIN service and the key under which it signs.
    pub(crate) async fn with(pin: PinFake, pin_keys: proofs::Keys) -> Self {
        Self::over(pin, pin_keys).await
    }
}

impl<P> World<P> {
    /// A world over any double of the PIN service.
    pub(crate) async fn over(pin: P, pin_keys: proofs::Keys) -> Self {
        let db = TestDb::new(identity::MIGRATIONS).await;
        let database = db.open("identity", kit_testdb::LIMITS);
        // The clock of the program stands at the real time, as the database does.
        let clock = Arc::new(FixedClock::new(kit_ids::SystemClock.now()));
        let answers = Arc::new(Answers::default());
        *answers.sim.lock().unwrap() = Some(Sim { changed_at: None });
        *answers.risk.lock().unwrap() = Some("allow");
        *answers.ussd.lock().unwrap() = Some(true);
        *answers.stops.lock().unwrap() = Some(CLEAR);
        PARTY.clone_into(&mut answers.person.lock().unwrap());
        *answers.face.lock().unwrap() = true;
        *answers.related.lock().unwrap() = Some(Vec::new());
        let sign_in = build(pin, pin_keys, (&answers, &clock), Settings::default());
        let key = PhoneKey::new();
        let mut context = kit_testdb::context(&database, "stf_1");
        let none = kit_flow::Boundaries::default();
        identity::add_token_key(&mut context, &none, "token-1", &key.public())
            .await
            .unwrap();
        let home = crate::lists::home();
        let signer = crate::lists::list_signer();
        let sign = |bytes: &[u8]| Some(signer.sign(bytes));
        let listed = identity::publish_list(&mut context, &none, home, &sign).await;
        assert_eq!(listed.unwrap(), Some(1));
        // The key has been known for longer than identity.keyOverlap (`IDN-051`).
        let _ = db.ask(
            "ALTER TABLE identity.token_key DISABLE TRIGGER USER; \
             UPDATE identity.token_key SET listed_at = listed_at - interval '8 days'; \
             ALTER TABLE identity.token_key ENABLE TRIGGER USER; \
             ALTER TABLE identity.token_key ENABLE ALWAYS TRIGGER guard",
        );
        answers.token_key.set(key).ok().unwrap();
        Self {
            db,
            database,
            sign_in,
            answers,
            clock,
            settings: Settings::default(),
        }
    }

    /// The same sign-in over this double with these settings.
    pub(crate) fn rebuilt(mut self, pin: P, pin_keys: proofs::Keys, settings: Settings) -> Self {
        self.sign_in = build(pin, pin_keys, (&self.answers, &self.clock), settings);
        self.settings = settings;
        self
    }

    pub(crate) fn context(&self) -> Context {
        kit_testdb::context(&self.database, "stf_1")
    }
}

impl World {
    /// The same database and parts with another PIN service.
    pub(crate) fn again(self, pin: PinFake, pin_keys: proofs::Keys) -> Self {
        let sign_in = build(pin, pin_keys, (&self.answers, &self.clock), self.settings);
        Self { sign_in, ..self }
    }

    /// The same sign-in with these settings.
    pub(crate) fn settle(mut self, settings: Settings) -> Self {
        self.sign_in = build(
            PinFake::samples("").unwrap(),
            proofs::Keys::new(Vec::new()).unwrap(),
            (&self.answers, &self.clock),
            settings,
        );
        self.settings = settings;
        self
    }
}

impl<P: Send + Sync> World<P> {
    pub(crate) fn now(&self) -> Instant {
        self.clock.now()
    }

    /// One change of the module, written directly.
    pub(crate) fn write(&self, statements: &str) {
        self.attempt(statements).unwrap();
    }

    /// The same, and what the database answered.
    pub(crate) fn attempt(&self, statements: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('test', sha256('a'), 'identity.StartSignIn', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE identity_write";
        self.db
            .psql("identity", &["BEGIN", cause, role, statements, "COMMIT"])
    }

    pub(crate) async fn start(
        &self,
        start: identity::IdentitySignInStart,
    ) -> identity::StartSignInResponse {
        let admitted = public::<op::StartSignIn>();
        let mut context = self.context();
        let sign_in = &self.sign_in;
        context
            .transaction(
                kit_db::Cause::operation("identity.StartSignIn"),
                async |tx| {
                    let request = identity::StartSignInRequest {
                        start: start.clone(),
                    };
                    let answer = sign_in.start_sign_in(tx, &admitted, request).await;
                    answer.map_err(|refusal| Broken(format!("{refusal:?}")))
                },
            )
            .await
            .unwrap()
    }
}

#[derive(Debug)]
pub(crate) struct Broken(#[expect(dead_code, reason = "shown when a test stops")] String);

impl From<DbError> for Broken {
    fn from(error: DbError) -> Self {
        Self(error.to_string())
    }
}

/// Bytes as the database reads them in `decode(…, 'hex')`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

/// The exact bytes of what was shown.
pub(crate) fn shown() -> String {
    Shown {
        release: Word::read("sha256:release-7").unwrap(),
        language: Word::read("en").unwrap(),
        lines: proofs::Hash::of(b"the lines as shown"),
    }
    .write()
    .unwrap()
}

pub(crate) fn cell() -> proofs::CellId {
    Word::read(CELL).unwrap()
}

/// The proof key of the watch, as a public point.
pub(crate) fn watch_public() -> Vec<u8> {
    PhoneKey::new().public()
}

/// The bytes of an identifier written in hexadecimal, with or without its hyphens.
pub(crate) fn bytes_of(text: &str) -> [u8; 16] {
    let text = text.trim().replace('-', "");
    u128::from_str_radix(&text, 16).unwrap().to_be_bytes()
}
