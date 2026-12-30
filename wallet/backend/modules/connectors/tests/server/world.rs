// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, a module on it and a simulator of the outside.

use core::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use connectors::{
    Alarm, CallOwner, CallbackHandler, ConnectorBuildContentRequest, ConnectorBuildContentResponse,
    ConnectorError, ConnectorHandleCallbackRequest, ConnectorHandleCallbackResponse,
    ConnectorHandleLinesRequest, ConnectorHandleResultRequest, ConnectorInboundAnswer,
    ConnectorModule, ConnectorUse, Description, FileHandler, HealthAnswer, HealthWord, Lines,
    OperationKind, OperationSpec, Owner, Ports, Program, Receiver, Registration, Settings, Trust,
};
use kit_contract::Refusal;
use kit_db::Context;
use kit_ids::{Clock, Instant, SeededRandom};
use kit_testdb::TestDb;
use proofs::{Env, Word};

use crate::sim::Sim;

pub(crate) const START: i64 = 1_796_000_000_000;
pub(crate) const CELL: &str = "cel_01jv0000000000000000000000";

pub(crate) fn identity(part: &str) -> String {
    format!("spiffe://{CELL}.test/{part}")
}

pub(crate) fn word<W: Word>(text: &str) -> W {
    W::read(text).unwrap_or_else(|_| panic!("a wrong sample: {text}"))
}

pub(crate) struct TestClock(pub(crate) AtomicI64);

impl Clock for TestClock {
    fn now(&self) -> Instant {
        Instant::from_unix_millis(self.0.load(Ordering::SeqCst)).unwrap()
    }
}

/// The part of the module that owns the calls.
#[derive(Default)]
pub(crate) struct Book {
    pub(crate) built: Mutex<Vec<(String, ConnectorBuildContentResponse)>>,
    pub(crate) results: Mutex<Vec<ConnectorHandleResultRequest>>,
    /// Whether the owner fails to store what is handed over.
    pub(crate) failing: Mutex<bool>,
    /// Every callback that was handed over.
    pub(crate) callbacks: Mutex<Vec<ConnectorHandleCallbackRequest>>,
    /// The decision for one that is waited for.
    pub(crate) decision: Mutex<Option<ConnectorInboundAnswer>>,
    /// Every part of a file that was stored.
    pub(crate) lines: Mutex<Vec<ConnectorHandleLinesRequest>>,
    /// How many further parts are stored before the owner fails.
    pub(crate) takes: Mutex<Option<usize>>,
    /// How long the owner takes for it, in milliseconds.
    pub(crate) thinking: Mutex<u64>,
}

impl CallbackHandler for Book {
    type Callback = ConnectorHandleCallbackRequest;
    type Decision = ConnectorHandleCallbackResponse;
    type Failure = ();

    fn handle_callback(
        &self,
        callback: Self::Callback,
    ) -> impl Future<Output = Result<Self::Decision, ()>> + Send {
        let failing = *self.failing.lock().unwrap();
        let thinking = *self.thinking.lock().unwrap();
        let answer = self.decision.lock().unwrap().clone();
        if !failing {
            self.callbacks.lock().unwrap().push(callback);
        }
        async move {
            tokio::time::sleep(core::time::Duration::from_millis(thinking)).await;
            if failing {
                Err(())
            } else {
                Ok(ConnectorHandleCallbackResponse { answer })
            }
        }
    }
}

impl FileHandler for Book {
    type Lines = ConnectorHandleLinesRequest;
    type Failure = ();

    fn handle_lines(&self, lines: Self::Lines) -> impl Future<Output = Result<(), ()>> + Send {
        let mut takes = self.takes.lock().unwrap();
        let stored = *takes != Some(0);
        if stored {
            *takes = takes.map(|n| n - 1);
            self.lines.lock().unwrap().push(lines);
        }
        core::future::ready(if stored { Ok(()) } else { Err(()) })
    }
}

impl CallOwner for Book {
    type BuildRequest = ConnectorBuildContentRequest;
    type Content = ConnectorBuildContentResponse;
    type Result = ConnectorHandleResultRequest;
    type Failure = ();

    fn build_content(
        &self,
        request: Self::BuildRequest,
    ) -> impl Future<Output = Result<Self::Content, ()>> + Send {
        let built = self.built.lock().unwrap();
        let key = request.request_key.as_str();
        let found = built
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, c)| c.clone());
        core::future::ready(found.ok_or(()))
    }

    fn handle_result(&self, result: Self::Result) -> impl Future<Output = Result<(), ()>> + Send {
        let failing = *self.failing.lock().unwrap();
        self.results.lock().unwrap().push(result);
        core::future::ready(if failing { Err(()) } else { Ok(()) })
    }
}

pub(crate) struct Around {
    pub(crate) settings: Mutex<Settings>,
    pub(crate) sim: Arc<Sim>,
    /// Connectors that have a program of their own beside the two below.
    pub(crate) programs: Mutex<std::collections::BTreeMap<String, Arc<Sim>>>,
    /// A second connector with a program of its own.
    pub(crate) other: Arc<Sim>,
    pub(crate) book: Arc<Book>,
    /// The environment of the cell.
    pub(crate) env: Mutex<Env>,
    /// What a run of the suite gives.
    pub(crate) report: Mutex<Option<connectors::ConnectorReport>>,
    /// The calendar document in force.
    pub(crate) calendar: Mutex<Option<serde_json::Value>>,
    pub(crate) alarms: Mutex<Vec<(String, Alarm)>>,
    db: Arc<TestDb>,
}

pub(crate) fn trust() -> Trust {
    Trust {
        cell: word(CELL),
        env: Env::Test,
        engine: identity("engine"),
        guard: identity("guard"),
        part: identity("connector"),
        watch: identity("watch"),
        keys: crate::signer::keys(),
    }
}

impl Around {
    pub(crate) fn sim_of(&self, connector: &str) -> Arc<Sim> {
        if let Some(own) = self.programs.lock().unwrap().get(connector) {
            return own.clone();
        }
        let sim = if connector == "sms-a" {
            &self.other
        } else {
            &self.sim
        };
        sim.clone()
    }
}

impl Ports for Around {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(self.settings.lock().unwrap().clone())
    }

    fn program(&self, connector: &str) -> Option<Arc<dyn Program>> {
        Some(self.sim_of(connector))
    }

    fn owner(&self, _: &str) -> Option<Arc<dyn Owner>> {
        Some(self.book.clone())
    }

    fn receiver(&self, _: &str) -> Option<Arc<dyn Receiver>> {
        Some(self.book.clone())
    }

    fn lines(&self, _: &str) -> Option<Arc<dyn Lines>> {
        Some(self.book.clone())
    }

    fn trust(&self) -> Arc<Trust> {
        Arc::new(Trust {
            env: *self.env.lock().unwrap(),
            ..trust()
        })
    }

    fn signers(&self) -> Arc<dyn configuration::sign::Trust> {
        Arc::new(crate::signed::signers())
    }

    fn text_complete(&self, key: &str) -> bool {
        !key.is_empty()
    }

    fn simulated(&self, _: &str, hosts: &[&str]) -> bool {
        hosts.iter().any(|h| h.starts_with("sim."))
    }

    fn processing(&self, _: &str, _: &str, _: &str) -> connectors::Processing {
        connectors::Processing::Permitted
    }

    fn suite(&self) -> Option<Arc<dyn connectors::Suite>> {
        let report = self.report.lock().unwrap().clone();
        report.map(|r| Arc::new(crate::signer::Suite(r)) as Arc<dyn connectors::Suite>)
    }

    fn report_keys(&self) -> Vec<[u8; 32]> {
        vec![crate::signer::report_key()]
    }

    fn calendar(&self, _: &str) -> Option<Arc<serde_json::Value>> {
        self.calendar.lock().unwrap().clone().map(Arc::new)
    }

    fn context(&self) -> Context {
        self.db.context("connector", "stf_1")
    }

    fn alarm(&self, connector: &str, what: Alarm) {
        self.alarms
            .lock()
            .unwrap()
            .push((connector.to_owned(), what));
    }
}

pub(crate) struct World {
    pub(crate) db: Arc<TestDb>,
    pub(crate) around: Arc<Around>,
    pub(crate) clock: Arc<TestClock>,
    pub(crate) module: ConnectorModule,
}

pub(crate) fn operation(name: &str, kind: OperationKind) -> OperationSpec {
    let value = kind == OperationKind::Value;
    OperationSpec {
        name: name.to_owned(),
        kind,
        main: value,
        enquiry: "supported",
        consent: false,
        purposes: if value {
            Vec::new()
        } else {
            vec!["enquiry".to_owned()]
        },
        per_minute: 1000,
        amounts: if value {
            vec![("XAF".to_owned(), 5_000_000)]
        } else {
            Vec::new()
        },
        timeout_ms: 300,
        not_found_after_ms: 120_000,
        kept_for_ms: 86_400_000,
        expected_ms: 1000,
    }
}

pub(crate) const SENDER: &str = "192.0.2.10";

fn rules() -> connectors::Rules {
    let callback = |name: &str, owner: &str, result: bool| connectors::CallbackSpec {
        name: name.to_owned(),
        owner: owner.to_owned(),
        result,
    };
    connectors::Rules {
        sender_addresses: vec![SENDER.to_owned()],
        callbacks: vec![
            callback("PaymentFinished", "movement", true),
            callback("PaymentReceived", "movement", false),
            callback("AuthorisationRequested", "cards", false),
        ],
        files: vec![connectors::FileSpec {
            kind: "account_statement".to_owned(),
            owner: "settlement".to_owned(),
            due_minute: 30,
            business_days: true,
        }],
        ..connectors::Rules::default()
    }
}

pub(crate) fn registration(connector: &str) -> Registration {
    Registration {
        connector_id: connector.to_owned(),
        types: vec!["payment_network".to_owned()],
        document_id: "cfg_01m8qedc00e008000000000001".to_owned(),
        digest: [7; 32],
        program: identity("program"),
        gate: identity("gate"),
        version: "1.4.0".to_owned(),
        build_id: [9; 32],
        operations: vec![
            operation("SendPayment", OperationKind::Value),
            operation("SendNotice", OperationKind::Effect),
            operation("DeliverFile", OperationKind::Effect),
            operation("LookUpBill", OperationKind::Reading),
            operation("GetPayment", OperationKind::Reading),
        ],
        rules: rules(),
    }
}

/// What the program and gate of this registration say when all is well after it has been
/// released as `active`.
pub(crate) fn good(registration: &Registration) -> HealthAnswer {
    let document = crate::signed::document(registration, ConnectorUse::Active);
    let release = crate::signed::release(&[(&registration.connector_id, &document)]);
    let mut registered = registration.clone();
    registered.digest = crate::signed::digest_in(&release, &registration.connector_id);
    described(&registered)
}

fn described(registration: &Registration) -> HealthAnswer {
    HealthAnswer {
        state: HealthWord::Ok,
        said: Description {
            gate: registration.gate.clone(),
            types: registration.types.clone(),
            version: registration.version.clone(),
            build_id: registration.build_id,
            operations: registration
                .operations
                .iter()
                .map(|o| o.name.clone())
                .collect(),
            digest: registration.digest,
        },
    }
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = Arc::new(TestDb::new(connectors::MIGRATIONS).await);
        let answer = good(&registration("net-a"));
        let around = Arc::new(Around {
            settings: Mutex::new(Settings::default()),
            sim: Arc::new(Sim::new(answer.clone())),
            other: Arc::new(Sim::new(answer)),
            book: Arc::default(),
            programs: Mutex::default(),
            report: Mutex::new(None),
            env: Mutex::new(Env::Test),
            calendar: Mutex::new(Some(serde_json::json!(
                {"weekend": [6, 7], "holidays": [{"date": "2026-01-01"}]}
            ))),
            alarms: Mutex::new(Vec::new()),
            db: db.clone(),
        });
        let clock = Arc::new(TestClock(AtomicI64::new(START)));
        let module = ConnectorModule::new(
            clock.clone(),
            Arc::new(SeededRandom::new(7)),
            around.clone(),
            &[3; 32],
        );
        Self {
            db,
            around,
            clock,
            module,
        }
    }

    pub(crate) fn context(&self) -> Context {
        self.db.context("connector", "stf_1")
    }

    pub(crate) fn advance(&self, millis: i64) {
        self.clock.0.fetch_add(millis, Ordering::SeqCst);
    }

    /// Registers a connector as active and lets three good health checks open it.
    pub(crate) async fn open(&self, connector: &str) {
        self.open_with(&registration(connector)).await;
    }

    pub(crate) async fn open_with(&self, registration: &Registration) {
        let mut ctx = self.context();
        let connector = registration.connector_id.as_str();
        self.release(registration, ConnectorUse::Prepared)
            .await
            .unwrap_or_else(|e| panic!("{connector}: {e:?}"));
        self.release(registration, ConnectorUse::Active)
            .await
            .unwrap();
        for _ in 0..3 {
            self.module.check(&mut ctx, connector).await.unwrap();
        }
    }

    /// Releases a registration with the signed document that covers it.
    pub(crate) async fn release(
        &self,
        registration: &Registration,
        r#use: ConnectorUse,
    ) -> Result<(), Refusal<ConnectorError>> {
        self.release_all(&[(registration.clone(), r#use)]).await
    }

    /// One release of several connectors. Program and gate describe each and hold its
    /// credential while it runs.
    pub(crate) async fn release_all(
        &self,
        connectors: &[(Registration, ConnectorUse)],
    ) -> Result<(), Refusal<ConnectorError>> {
        let documents: Vec<_> = connectors
            .iter()
            .map(|(r, r#use)| (r.connector_id.clone(), crate::signed::document(r, *r#use)))
            .collect();
        let named: Vec<_> = documents.iter().map(|(n, d)| (n.as_str(), d)).collect();
        let release = crate::signed::release(&named);
        let mut connectors = connectors.to_vec();
        let mut lent = Vec::new();
        for (r, _) in &mut connectors {
            r.digest = crate::signed::digest_in(&release, &r.connector_id);
            let sim = self.sim(&r.connector_id);
            *sim.health.lock().unwrap() = Some(described(r));
            let mut held = sim.credentials.lock().unwrap();
            if held.is_empty() {
                let current = connectors::ConnectorCredentialState::Current;
                let mut client = crate::sim::credential("client", &"ab".repeat(8), current);
                client.tested_at = Some(Instant::from_unix_millis(START).unwrap());
                held.push(client);
                lent.push(sim.clone());
            }
        }
        let mut ctx = self.context();
        let done = self.module.release(&mut ctx, &connectors, &release).await;
        for sim in lent {
            sim.credentials.lock().unwrap().clear();
        }
        done
    }

    fn sim(&self, connector: &str) -> Arc<Sim> {
        self.around.sim_of(connector)
    }

    /// A statement of somebody with the rights of the module, to set up or to attack.
    pub(crate) fn by_hand(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'connector.Test', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE connector_write";
        self.db
            .psql("connector", &["BEGIN", cause, role, statement, "COMMIT"])
    }

    pub(crate) fn health(&self, connector: &str) -> String {
        self.db.ask(&format!(
            "SELECT state || ' ' || coalesce(reason, '-') FROM connector.health \
             WHERE connector_id = '{connector}'"
        ))
    }
}

/// The caller with a key of its own, as every new intention has one.
pub(crate) fn fresh<O: kit_contract::Declared>(
    ask: &kit_contract::testing::Ask,
) -> kit_contract::Admitted<O> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let key = format!("00000000-0000-4000-a000-{n:012}");
    let call = ask
        .call()
        .unwrap()
        .with_key(kit_contract::UuidText::parse(&key).unwrap());
    kit_contract::Admitted::check(&call).unwrap()
}
