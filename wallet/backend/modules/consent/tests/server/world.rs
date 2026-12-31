// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, and the world around the module.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use consent::{
    Answer, ConsentApi, ConsentError, ConsentModule, ConsentPurpose, Due, Outside, Person, Ports,
    Processing, Secrets, Settings, StepRule, Text, op,
};
use kit_contract::testing::{Ask, COMPANY, PERSON};
use kit_contract::{Admitted, Approval, Caller, Declared, Refusal, UuidText, Wire};
use kit_db::Context;
use kit_ids::{FixedClock, Random, SeededRandom};
use kit_ids::{Instant, PartyId};
use kit_testdb::TestDb;
use serde_json::{Value, json};

/// The minor in these tests; `PERSON` is the guardian.
/// A party that nobody knows.
pub(crate) const UNKNOWN: &str = "pty_01m8qedc00e00800000000000f";
pub(crate) const MINOR: &str = COMPANY;
pub(crate) const OUTLET: &str = "agt_01m8qedc00e008000000000001";
pub(crate) const PARTNER: &str = "ptn_01m8qedc00e008000000000001";

/// What the tests change about the world around the module.
#[derive(Default)]
pub(crate) struct Facts {
    pub(crate) evidenced: AtomicBool,
    pub(crate) money_open: AtomicBool,
    pub(crate) still_open: AtomicBool,
    pub(crate) case_free: AtomicBool,
    pub(crate) grown: AtomicBool,
    /// `PERSON` is below the majority age.
    pub(crate) young: AtomicBool,
    pub(crate) unchecked: AtomicBool,
    /// `messages` owes a part of a copy too.
    pub(crate) asks_messages: AtomicBool,
    /// `consent.retentionClaim`, if not the default.
    pub(crate) claim: AtomicU32,
}

/// Random values, but one next value can be fixed, so that an ID of a sample comes to exist.
pub(crate) struct Scripted {
    next: Mutex<Option<u8>>,
    seeded: SeededRandom,
}

impl Random for Scripted {
    fn fill(&self, buffer: &mut [u8]) {
        match (self.next.lock().unwrap().take(), buffer.last_mut()) {
            (Some(last), Some(_)) => {
                buffer.fill(0);
                if let Some(end) = buffer.last_mut() {
                    *end = last;
                }
            }
            _ => self.seeded.fill(buffer),
        }
    }
}

struct World0(Arc<Facts>);

impl Ports for World0 {
    fn settings(&self) -> Settings {
        let mut settings = Settings::default();
        let claim = self.0.claim.load(Ordering::SeqCst);
        if claim > 0 {
            settings.retention_claim = claim;
        }
        settings
    }
    fn current_text(&self, purpose: ConsentPurpose, _: &str) -> Option<Text> {
        let written = purpose.write();
        let id = written.as_str()?.strip_prefix("CONSENT_PURPOSE_")?;
        Some(Text {
            id: id.to_ascii_lowercase(),
            version: "4".to_owned(),
        })
    }
    fn person(&self, party: PartyId) -> Option<Person> {
        if party.to_string() == UNKNOWN {
            return None;
        }
        if party.to_string() == MINOR && !self.0.grown.load(Ordering::SeqCst) {
            return Some(Person::Minor(vec![PERSON.parse().ok()?]));
        }
        if party.to_string() == PERSON && self.0.young.load(Ordering::SeqCst) {
            return Some(Person::Minor(vec![COMPANY.parse().ok()?]));
        }
        Some(Person::Adult)
    }
    fn agent_proof(&self, _: PartyId, _: &str, outlet: &str, proof: &str) -> bool {
        outlet == OUTLET && proof == "signed"
    }
    fn incident_steps(&self, class: &str) -> Option<Vec<StepRule>> {
        let step = |receiver: &str, due| StepRule {
            receiver: receiver.to_owned(),
            form: "first".to_owned(),
            due,
        };
        (class == "I1").then(|| {
            vec![
                step("supervisor", Due::Hours(4)),
                step("regulator", Due::Hours(72)),
                step("bank", Due::Months(1)),
                step("persons", Due::WithoutDelay),
            ]
        })
    }
    fn business_due(&self, _: Instant, _: u32) -> Option<Instant> {
        None
    }
    fn data_locations(&self) -> Vec<String> {
        vec!["ET".to_owned()]
    }
    fn permits(&self) -> Vec<(String, Instant)> {
        // Ends in March 2027; the tests move the clock.
        let until = Instant::from_unix_millis(1_804_000_000_000).ok();
        until
            .into_iter()
            .map(|until| ("permit_17".to_owned(), until))
            .collect()
    }
    fn processors(&self) -> Vec<Processing> {
        vec![Processing {
            source: "connector.bureau".to_owned(),
            category: "cases".to_owned(),
            purpose: "credit".to_owned(),
            legal_basis: "consent".to_owned(),
            receivers: vec!["bureau".to_owned()],
            locations: vec!["ET".to_owned()],
        }]
    }
    fn open_matters(&self, _: PartyId) -> Option<bool> {
        Some(self.0.money_open.load(Ordering::SeqCst))
    }
    fn cases_concern(&self, _: PartyId, _: &[String]) -> Option<bool> {
        // Not known, or known to be of somebody else.
        self.0.case_free.load(Ordering::SeqCst).then_some(false)
    }
    fn relationship_closed(&self, _: PartyId) -> Option<bool> {
        Some(!self.0.still_open.load(Ordering::SeqCst))
    }
    fn identity_checked(&self, party: PartyId) -> bool {
        party.to_string() == PERSON && !self.0.unchecked.load(Ordering::SeqCst)
    }
    fn correction_evidenced(&self, _: PartyId, _: &str) -> bool {
        self.0.evidenced.load(Ordering::SeqCst)
    }
    fn holders(&self) -> Vec<String> {
        let messages = self.0.asks_messages.load(Ordering::SeqCst);
        let mut holders = vec!["lending".to_owned(), "onboarding".to_owned()];
        holders.extend(messages.then(|| "messages".to_owned()));
        holders
    }
}

pub(crate) struct Silent;

impl Outside for Silent {
    fn tell_receiver<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { false })
    }
    fn build_copy<'a>(&'a self, _: &'a str, _: &'a [String]) -> Answer<'a, Option<String>> {
        Box::pin(async { Some("file-1".to_owned()) })
    }
    fn find_affected<'a>(
        &'a self,
        _: &'a [String],
        _: &'a str,
    ) -> Answer<'a, Option<Vec<PartyId>>> {
        let found = vec![
            PERSON.parse().unwrap(),
            MINOR.parse().unwrap(),
            PERSON.parse().unwrap(),
        ];
        Box::pin(async { Some(found) })
    }
    fn delete_file<'a>(&'a self, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { true })
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: ConsentModule,
    pub(crate) facts: Arc<Facts>,
    pub(crate) clock: Arc<FixedClock>,
    random: Arc<Scripted>,
    keys: AtomicU64,
}

pub(crate) type Outcome<T> = Result<T, Refusal<ConsentError>>;

/// The code with which a call ended; empty for an answer.
pub(crate) fn code<T>(outcome: &Outcome<T>) -> String {
    outcome
        .as_ref()
        .err()
        .map_or_else(String::new, |e| format!("{e:?}"))
}

pub(crate) fn request<O: Declared>(value: Value) -> O::Request {
    O::Request::accept(value).unwrap()
}

/// A write operation in a transaction of its own, committed only where it answers.
macro_rules! call {
    ($world:expr, $method:ident, $op:ty, $admitted:expr, $request:expr) => {{
        let mut context = $world.context();
        let admitted: kit_contract::Admitted<$op> = $admitted;
        let request: serde_json::Value = $request;
        let module = $world.module.clone();
        let done: Result<_, crate::world::Failed> = context
            .transaction_boxed(kit_db::Cause::operation("consent.Test"), |tx| {
                let (module, admitted) = (module.clone(), &admitted);
                let request = crate::world::request::<$op>(request.clone());
                Box::pin(async move {
                    let answer = consent::ConsentApi::$method(&module, tx, admitted, request).await;
                    answer.map_err(crate::world::Failed::Refused)
                })
            })
            .await;
        done.map_err(crate::world::Failed::refusal)
    }};
}
pub(crate) use call;

#[derive(Debug)]
pub(crate) enum Failed {
    Refused(Refusal<ConsentError>),
    Database(kit_db::DbError),
}

impl From<kit_db::DbError> for Failed {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

impl Failed {
    pub(crate) fn refusal(self) -> Refusal<ConsentError> {
        match self {
            Self::Refused(refusal) => refusal,
            Self::Database(error) => panic!("database: {error:?}"),
        }
    }
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(consent::MIGRATIONS).await;
        let now = db.ask("SELECT (extract(epoch FROM now()) * 1000)::bigint");
        let now = Instant::from_unix_millis(now.parse().unwrap()).unwrap();
        let facts = Arc::new(Facts::default());
        let clock = Arc::new(FixedClock::new(now));
        let random = Arc::new(Scripted {
            next: Mutex::default(),
            seeded: SeededRandom::new(7),
        });
        let module = ConsentModule::new(
            clock.clone(),
            random.clone(),
            Arc::new(World0(facts.clone())),
            Secrets::new(&[1; 32], &[2; 32]).unwrap(),
        );
        Self {
            db,
            module,
            facts,
            clock,
            random,
            // Above the key of the samples (`00000000-0000-4000-8000-000000000001`).
            keys: AtomicU64::new(100),
        }
    }

    /// The next ID has this last byte and the time of the clock.
    pub(crate) fn next_id(&self, last: u8) {
        *self.random.next.lock().unwrap() = Some(last);
    }

    /// Changes a row as the owner of the database, past every guard: what only time would do.
    pub(crate) fn by_the_owner(&self, table: &str, change: &str) {
        let _ = self.db.ask(&format!(
            "ALTER TABLE consent.{table} DISABLE TRIGGER ALL; {change};
             ALTER TABLE consent.{table} ENABLE TRIGGER ALL"
        ));
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("consent", "stf_1")
    }

    /// A call of this caller under a key of its own.
    pub(crate) fn by<O: Declared>(&self, ask: &Ask) -> Admitted<O> {
        let key = self.keys.fetch_add(1, Ordering::Relaxed);
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
    }

    pub(crate) fn as_<O: Declared>(&self, caller: Caller) -> Admitted<O> {
        self.by(&Ask::new(O::OPERATION, caller).unwrap())
    }

    pub(crate) async fn check(
        &self,
        party: &str,
        purpose: &str,
        receiver: Option<&str>,
        scope: &str,
    ) -> bool {
        let admitted = self.as_::<op::Check>(Caller::System);
        let scope: Vec<&str> = Some(scope).filter(|s| !s.is_empty()).into_iter().collect();
        let mut value = json!({"partyId": party, "purpose": format!("CONSENT_PURPOSE_{purpose}"),
            "scope": scope});
        if let Some(receiver) = receiver {
            value["receiver"] = receiver.into();
        }
        let request = request::<op::Check>(value);
        let mut context = self.context();
        self.module
            .check(&mut context, &admitted, request)
            .await
            .unwrap()
            .allowed
    }
}

/// The cause without which the database takes no change.
pub(crate) const CAUSE: &str = "SELECT kit.open_cause('by-hand', sha256('a'), 'consent.Give', \
     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

impl World {
    /// Whether the database refuses this statement of the role of the module.
    pub(crate) fn refuses(&self, statement: &str) -> bool {
        let said = self.answer(statement);
        // A rule, a check, a second row or a missing right; no fault of the statement itself.
        let rule = ["WC003", "23514", "23505", "42501"];
        assert!(
            said.starts_with("Ok") || rule.iter().any(|code| said.contains(code)),
            "{statement}: {said}"
        );
        said.starts_with("Err")
    }

    /// What the database says when the role of the module writes this.
    pub(crate) fn answer(&self, statement: &str) -> String {
        let role = "SET LOCAL ROLE consent_write";
        let done = self
            .db
            .psql("postgres", &["BEGIN", CAUSE, role, statement, "COMMIT"]);
        format!("{done:?}")
    }

    /// A call of staff with these signatures.
    pub(crate) fn staff<O: Declared>(&self, approval: &[Approval]) -> Admitted<O> {
        let ask = Ask::new(O::OPERATION, Caller::Staff).unwrap();
        self.by(&ask.showing(approval))
    }
}

/// A request to give a partner access, by tick.
pub(crate) fn partner(party: &str, scope: &[&str]) -> Value {
    json!({"partyId": party, "purpose": "CONSENT_PURPOSE_PARTNER_SHARE",
        "textId": "partner_share", "textVersion": "4", "language": "en",
        "method": "CONSENT_METHOD_TICK", "proofRef": "screen-1", "receiver": PARTNER,
        "scope": scope})
}
