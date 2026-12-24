// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, and a module on it.

use core::time::Duration;
use std::sync::{Arc, Mutex};

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Declared, UuidText, Value, Wire};
use kit_db::{Cause, Context};
use kit_ids::{SeededRandom, SystemClock};
use kit_testdb::TestDb;
use risk::{
    Catalog, DecideResponse, Later, Observation, Ports, RiskApi, RiskConfirmation, RiskModule,
    RiskOutcome, RuleSet, Settings, op,
};

/// A cause, without which the database takes no change.
pub(crate) const CAUSE: &str = "SELECT kit.open_cause('by-hand', sha256('a'), \
    'risk.ConfirmListEntry', '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

pub(crate) const PARTY: &str = "pty_01m8qedc00e008000000000001";
pub(crate) const OTHER: &str = "pty_01m8qedc00e008000000000002";

/// The parts around the module, as a test sets them.
pub(crate) struct Around {
    pub(crate) settings: Mutex<Settings>,
    /// Milliseconds that the outside score takes; 0 for no connector.
    pub(crate) score_after: Mutex<u64>,
    /// What was handed to the connector; nothing where it is not active.
    pub(crate) reports: Mutex<Option<Vec<String>>>,
    pub(crate) accept: Mutex<bool>,
    pub(crate) differ: Mutex<i64>,
    pub(crate) account: Mutex<Option<String>>,
}

impl Ports for Around {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(self.settings.lock().unwrap().clone())
    }

    fn protection_evidence<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        evidence: &'a [RiskConfirmation],
    ) -> Later<'a, bool> {
        let good = evidence.iter().all(|e| e.evidence.as_str() == "Z29vZA==");
        Box::pin(core::future::ready(good))
    }

    fn person_answered<'a>(&'a self, _: &'a str, proof: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(proof == "cGFzcw=="))
    }

    fn account_of<'a>(&'a self, _: &'a str) -> Later<'a, Option<String>> {
        let account = self.account.lock().unwrap().clone();
        Box::pin(core::future::ready(account))
    }

    fn reports_to_connector(&self) -> bool {
        self.reports.lock().unwrap().is_some()
    }

    fn report<'a>(&'a self, body: &'a str) -> Later<'a, bool> {
        let taken = *self.accept.lock().unwrap();
        if let Some(sent) = self.reports.lock().unwrap().as_mut()
            && !taken
        {
            sent.push(body.to_owned());
        }
        Box::pin(core::future::ready(taken))
    }

    fn signals_differ(&self, count: i64) {
        *self.differ.lock().unwrap() += count;
    }

    fn score<'a>(&'a self, _: &'a str) -> Option<Later<'a, Option<u32>>> {
        let after = *self.score_after.lock().unwrap();
        (after > 0).then(|| -> Later<'a, Option<u32>> {
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(after)).await;
                Some(910)
            })
        })
    }
}

/// A rule of the kind `payment` in the pack `test`.
pub(crate) fn rule(id: &str, when: &str, decision: &str, priority: u32) -> String {
    format!(
        r#"{{"id":"{id}","pack":"test","runs":"before","kinds":["payment"],"when":{when},
        "outcome":{{{decision}}},"reason_code":"{id}","priority":{priority},"mode":"active",
        "valid_from":"2020-01-01T00:00:00Z"}}"#
    )
}

pub(crate) fn catalog() -> Catalog {
    Catalog {
        warnings: vec!["remote_access".to_owned()],
        ..Catalog::default()
    }
}

pub(crate) fn set(rules: &[String]) -> RuleSet {
    RuleSet::read(1, &format!("[{}]", rules.join(",")), "[]", &catalog()).unwrap()
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: RiskModule,
    pub(crate) around: Arc<Around>,
}

impl World {
    pub(crate) async fn new(rules: &[String]) -> Self {
        let db = TestDb::new(risk::MIGRATIONS).await;
        let mut settings = Settings::new(set(rules), "XAF", "CM");
        settings.decision_deadline_ms = 20_000;
        let around = Arc::new(Around {
            settings: Mutex::new(settings),
            score_after: Mutex::new(0),
            reports: Mutex::new(None),
            accept: Mutex::new(false),
            differ: Mutex::new(0),
            account: Mutex::new(None),
        });
        let module = RiskModule::new(
            Arc::new(SystemClock),
            Arc::new(SeededRandom::new(7)),
            around.clone(),
            &[9; 32],
        );
        let world = Self { db, module, around };
        world.fed().await;
        world
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("risk", "stf_1")
    }

    /// Changes a row behind the back of its guard, to set up what only time would bring.
    pub(crate) fn tamper(&self, statement: &str) {
        let replica = "SET LOCAL session_replication_role = replica";
        self.db
            .psql("postgres", &["BEGIN", CAUSE, replica, statement, "COMMIT"])
            .unwrap();
    }

    /// The events are up to date.
    async fn fed(&self) {
        let at = kit_ids::Clock::now(&SystemClock);
        self.observe(Observation::FedUpTo(at)).await;
    }

    pub(crate) async fn observe(&self, seen: Observation<'_>) {
        let mut ctx = self.context();
        ctx.transaction_boxed(Cause::operation("risk.Observe"), |tx| {
            Box::pin(async move {
                self.module.observe(tx, seen).await.unwrap();
                Ok::<_, kit_db::DbError>(())
            })
        })
        .await
        .unwrap();
    }

    pub(crate) async fn decide(&self, key: u32, request: &Value) -> DecideResponse {
        let admitted = admitted::<op::Decide>(Caller::System, key, &[]);
        let request = <op::Decide as Declared>::Request::accept(request.clone()).unwrap();
        let mut ctx = self.context();
        self.module
            .decide(&mut ctx, &admitted, request)
            .await
            .unwrap()
    }

    pub(crate) async fn outcome(&self, key: u32, request: &Value) -> RiskOutcome {
        self.decide(key, request).await.decision
    }
}

/// An admitted call with its own key, with more approval than the lightest if asked for.
pub(crate) fn admitted<O: Declared>(
    caller: Caller,
    key: u32,
    approval: &[Approval],
) -> Admitted<O> {
    let mut ask = Ask::new(O::OPERATION, caller).unwrap();
    if !approval.is_empty() {
        ask = ask.showing(approval);
    }
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

/// The request of a payment of this many francs to this payee.
pub(crate) fn payment(movement: u32, amount: i64, payee: &str) -> Value {
    serde_json::from_str(&format!(
        r#"{{"kind":"RISK_DECISION_KIND_PAYMENT",
        "subjectId":"mov_01m8qedc00e0080000000{movement:05}","partyId":"{PARTY}",
        "quoteId":"qte_01m8qedc00e008000000000001","startedBy":"RISK_STARTED_BY_PERSON",
        "type":"transfer","payeeRef":"{payee}",
        "amount":{{"currencyCode":"XAF","minorUnits":"{amount}"}}}}"#
    ))
    .unwrap()
}
