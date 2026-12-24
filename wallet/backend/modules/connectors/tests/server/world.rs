// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, a module on it and a simulator of the outside.

use std::sync::{Arc, Mutex};

use connectors::{
    Alarm, ConnectorModule, ConnectorUse, Description, Exchange, HealthAnswer, HealthWord, Inquiry,
    Later, OperationKind, OperationSpec, Owner, Ports, Program, Registration, Reply, Settings,
    Trust,
};
use kit_db::Context;
use kit_ids::{FixedClock, SeededRandom};
use kit_testdb::TestDb;
use proofs::{Env, Keys, Word};

pub(crate) const START: i64 = 1_796_000_000_000;
pub(crate) const CELL: &str = "cel_01jv0000000000000000000000";

pub(crate) fn identity(part: &str) -> String {
    format!("spiffe://{CELL}.test/{part}")
}

pub(crate) fn word<W: Word>(text: &str) -> W {
    W::read(text).unwrap_or_else(|_| panic!("a wrong sample: {text}"))
}

/// What the simulator of program and gate does.
pub(crate) struct Sim {
    pub(crate) identity: Mutex<String>,
    pub(crate) health: Mutex<Option<HealthAnswer>>,
}

impl Program for Sim {
    fn identity(&self) -> String {
        self.identity.lock().unwrap().clone()
    }

    fn health(&self) -> Later<'_, Option<HealthAnswer>> {
        let answer = self.health.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn send(&self, _: Exchange) -> Later<'_, Option<Reply>> {
        Box::pin(async { None })
    }

    fn enquire(&self, _: Inquiry) -> Later<'_, Option<Reply>> {
        Box::pin(async { None })
    }
}

pub(crate) struct Around {
    pub(crate) settings: Mutex<Settings>,
    pub(crate) sim: Arc<Sim>,
    pub(crate) alarms: Mutex<Vec<(String, Alarm)>>,
    db: Arc<TestDb>,
}

impl Ports for Around {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(self.settings.lock().unwrap().clone())
    }

    fn program(&self, _: &str) -> Option<Arc<dyn Program>> {
        Some(self.sim.clone())
    }

    fn owner(&self, _: &str) -> Option<Arc<dyn Owner>> {
        None
    }

    fn trust(&self) -> Arc<Trust> {
        Arc::new(Trust {
            cell: word(CELL),
            env: Env::Test,
            engine: identity("engine"),
            guard: identity("guard"),
            keys: Keys::new(Vec::new()).unwrap(),
        })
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
            operation("LookUpBill", OperationKind::Reading),
        ],
    }
}

/// What the program and gate of this registration say when all is well.
pub(crate) fn good(registration: &Registration) -> HealthAnswer {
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
        let around = Arc::new(Around {
            settings: Mutex::new(Settings::default()),
            sim: Arc::new(Sim {
                identity: Mutex::new(identity("program")),
                health: Mutex::new(Some(good(&registration("net-a")))),
            }),
            alarms: Mutex::new(Vec::new()),
            db: db.clone(),
        });
        let module = ConnectorModule::new(
            Arc::new(FixedClock::new(
                kit_ids::Instant::from_unix_millis(START).unwrap(),
            )),
            Arc::new(SeededRandom::new(7)),
            around.clone(),
            &[3; 32],
        );
        Self { db, around, module }
    }

    pub(crate) fn context(&self) -> Context {
        self.db.context("connector", "stf_1")
    }

    /// Registers a connector as active and lets three good health checks open it.
    pub(crate) async fn open(&self, connector: &str) {
        let mut ctx = self.context();
        let registration = registration(connector);
        for r#use in [ConnectorUse::Prepared, ConnectorUse::Active] {
            self.module
                .register(&mut ctx, &registration, r#use)
                .await
                .unwrap();
        }
        for _ in 0..3 {
            self.module.check(&mut ctx, connector).await.unwrap();
        }
    }

    pub(crate) fn health(&self, connector: &str) -> String {
        self.db.ask(&format!(
            "SELECT state || ' ' || coalesce(reason, '-') FROM connector.health \
             WHERE connector_id = '{connector}'"
        ))
    }
}
