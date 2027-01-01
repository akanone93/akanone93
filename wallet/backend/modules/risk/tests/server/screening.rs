// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Screening: no answer is never clean, lists only become newer, and one person alone
//! neither confirms a match nor calls it false.

use kit_contract::{Caller, Declared, Value, Wire};
use kit_ids::{Instant, SystemClock};
use risk::{Person, RiskApi, RiskOutcome, RiskScreeningResult, ScreenAnswer, op};

use crate::world::{PARTY, World, admitted, payment};

const PAYEE: &str = "pty_01m8qedc00e008000000000009";
const MOVE: &str = "mov_01m8qedc00e008000000000007";

pub(crate) fn now_ms() -> i64 {
    kit_ids::Clock::now(&SystemClock).unix_millis()
}

pub(crate) fn update(version: &str, ms: i64) -> Value {
    let at = Instant::from_unix_millis(ms).unwrap();
    serde_json::json!({"list":"un","listVersion":version,"publishedAt":at.to_string()})
}

impl World {
    pub(crate) async fn receive(&self, key: u32, body: Value) -> bool {
        let call = admitted::<op::ReceiveListUpdate>(Caller::Connector, key, &[]);
        let request = <op::ReceiveListUpdate as Declared>::Request::accept(body).unwrap();
        let mut ctx = self.context();
        let (module, call, request) = (&self.module, &call, &request);
        ctx.transaction_boxed(kit_db::Cause::operation("risk.ReceiveListUpdate"), |tx| {
            Box::pin(async move {
                let found = module.receive_list_update(tx, call, request.clone()).await;
                Ok::<_, kit_db::DbError>(found.is_ok())
            })
        })
        .await
        .unwrap()
    }

    pub(crate) async fn screen(&self, key: u32) -> RiskScreeningResult {
        let body = serde_json::json!({"cause":"RISK_SCREENING_CAUSE_PAYMENT","movementId":MOVE,
            "payeeRef":PAYEE});
        let call = admitted::<op::Screen>(Caller::System, key, &[]);
        let request = <op::Screen as Declared>::Request::accept(body).unwrap();
        let mut ctx = self.context();
        self.module
            .screen(&mut ctx, &call, request)
            .await
            .unwrap()
            .result
    }

    /// The provider answers with these hits, each with its names and similarity.
    pub(crate) fn answers(&self, name: &str, hits: &[(&str, u32)]) {
        let hits = hits.iter().map(|(entry, similarity)| {
            let body = serde_json::json!({"list":"un","entry":entry,"similarity":{"value":similarity},
                "entryFingerprint":"a".repeat(64),"attributes":[]});
            <risk::RiskHit as Wire>::accept(body).unwrap()
        });
        *self.around.answer.lock().unwrap() = Some(ScreenAnswer {
            list_versions: vec!["un.v2".to_owned()],
            hits: hits.collect(),
        });
        *self.around.person.lock().unwrap() = Some(Person {
            names: vec![name.to_owned()],
            birth_year: Some(1980),
        });
    }
}

fn abroad(movement_payee: &str) -> Value {
    let mut request = payment(7, 100, movement_payee);
    request["destinationCountry"] = "DE".into();
    request
}

// Verifies: RSK-062, RSK-060.
#[tokio::test]
async fn without_an_answer_or_a_usable_list_nothing_is_clean() {
    let world = World::new(&[]).await;
    // Not screened at all.
    assert_eq!(world.outcome(1, &abroad(PAYEE)).await, RiskOutcome::Hold);
    // No list is known yet, then no answer.
    world.answers("Anna Smith", &[]);
    assert_eq!(world.screen(2).await, RiskScreeningResult::Unclear);
    assert!(world.receive(3, update("v2", now_ms() - 1_000)).await);
    *world.around.answer.lock().unwrap() = None;
    assert_eq!(world.screen(4).await, RiskScreeningResult::Unclear);
    assert_eq!(
        world.outcome(5, &payment(8, 100, PAYEE)).await,
        RiskOutcome::Hold
    );
}

// Verifies: RSK-064.
#[tokio::test]
async fn an_old_or_stale_update_of_a_list_is_refused() {
    let world = World::new(&[]).await;
    assert!(world.receive(1, update("v2", now_ms() - 1_000)).await);
    assert!(!world.receive(2, update("v1", now_ms() - 5_000)).await);
    assert!(
        !world
            .receive(3, update("v3", now_ms() - 3 * 86_400_000))
            .await
    );
    assert!(!world.receive(4, update("v3", now_ms() + 3_600_000)).await);
    assert_eq!(world.db.ask("SELECT version FROM risk.list_state"), "v2");
    *world.around.parties.lock().unwrap() = vec![PARTY.to_owned(), PAYEE.to_owned()];
    world.answers("Anna Smith", &[]);
    let mut ctx = world.context();
    world.module.keep_up(&mut ctx).await.unwrap();
    // One that runs for too long is told to staff, until it has ended.
    let late = || *world.around.rescreen_late.lock().unwrap();
    assert_eq!(late(), 0);
    let old = "UPDATE risk.rescreen SET started_at = now() - interval '25 hours'";
    world
        .db
        .psql("postgres", &["BEGIN", crate::world::CAUSE, old, "COMMIT"])
        .unwrap();
    for _ in 0..2 {
        world.module.keep_up(&mut ctx).await.unwrap();
    }
    let key = "risk.rescreenTime";
    assert_eq!(late(), 1, "{key}");
    let screened = "SELECT count(DISTINCT subject) FROM risk.screening WHERE cause = 'list_update'";
    assert_eq!(world.db.ask(screened), "2");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM risk.rescreen WHERE NOT done"),
        "0"
    );
}

// Verifies: RSK-061, RSK-062.
#[tokio::test]
async fn a_name_written_differently_still_holds_the_payment() {
    let world = World::new(&[]).await;
    assert!(world.receive(1, update("v2", now_ms() - 1_000)).await);
    *world.around.entry.lock().unwrap() = vec!["Владимир Петров".to_owned()];
    world.answers("PETROV, Vladimir", &[("e1", 100_000)]);
    assert_eq!(world.screen(2).await, RiskScreeningResult::Unclear);
    assert_eq!(world.outcome(3, &abroad(PAYEE)).await, RiskOutcome::Hold);
    world.answers("Anna Smith", &[("e1", 100_000)]);
    let other = "UPDATE risk.screening SET state = 'clear' WHERE state = 'unclear'";
    world.tamper(other);
    assert_eq!(world.screen(4).await, RiskScreeningResult::Clear);
}

// Verifies: RSK-065, RSK-066.
#[tokio::test]
async fn one_person_alone_decides_no_match() {
    let world = World::new(&[]).await;
    for result in ["match", "no_match"] {
        let statement =
            format!("UPDATE risk.screening SET state = '{result}' WHERE state = 'unclear'");
        let cause = crate::world::CAUSE;
        let role = "SET LOCAL ROLE risk_write";
        assert_eq!(world.screen(1).await, RiskScreeningResult::Unclear);
        let found = world
            .db
            .psql("postgres", &["BEGIN", cause, role, &statement, "COMMIT"]);
        assert!(found.is_err(), "{result}");
    }
    let alone = "INSERT INTO risk.case_file (id, kind, subject, state, result, proposed_by,
        decided_by, due_at) VALUES (gen_random_uuid(), 'screening', 'x', 'decided', 'match',
        'stf_1', 'stf_1', now())";
    let found = world
        .db
        .psql("postgres", &["BEGIN", crate::world::CAUSE, alone, "COMMIT"]);
    assert!(found.is_err());
}

impl World {
    /// The open case of the screening, claimed and then decided by this step.
    async fn case(&self, key: u32, step: &str, result: &str) -> bool {
        let id = self.db.ask(
            "SELECT id FROM risk.case_file WHERE kind = 'screening' AND state <> 'decided' LIMIT 1",
        );
        let id = kit_ids::CaseId::from_bytes(uuid_bytes(&id))
            .unwrap()
            .to_string();
        let revision = self.db.ask(
            "SELECT revision FROM risk.case_file WHERE kind = 'screening' AND state <> 'decided' LIMIT 1",
        );
        let body = serde_json::json!({"caseId":id,"etag":revision,"reasonCode":"checked",
            "step":format!("RISK_DECIDE_STEP_{step}"),
            "result":format!("RISK_CASE_RESULT_{result}")});
        let request = <op::DecideCase as Declared>::Request::accept(body).unwrap();
        let held =
            kit_contract::testing::Ask::new(<op::DecideCase as Declared>::OPERATION, Caller::Staff)
                .unwrap()
                .holding("wallet.risk.screening");
        let key = kit_contract::UuidText::parse(&format!("00000000-0000-4000-9000-{key:012}"));
        let call = held.call().unwrap().with_key(key.unwrap());
        let call = kit_contract::Admitted::<op::DecideCase>::check(&call).unwrap();
        let mut ctx = self.context();
        let (module, call, request) = (&self.module, &call, &request);
        ctx.transaction_boxed(kit_db::Cause::operation("risk.DecideCase"), |tx| {
            Box::pin(async move {
                let found = module.decide_case(tx, call, request.clone()).await;
                Ok::<_, kit_db::DbError>(found.is_ok())
            })
        })
        .await
        .unwrap()
    }
}

fn uuid_bytes(text: &str) -> [u8; 16] {
    let digits: String = text.trim().chars().filter(|c| *c != '-').collect();
    u128::from_str_radix(&digits, 16).unwrap().to_be_bytes()
}

// Verifies: RSK-065, RSK-084.
#[tokio::test]
async fn an_unclaimed_case_is_not_decided() {
    let world = World::new(&[]).await;
    assert_eq!(world.screen(1).await, RiskScreeningResult::Unclear);
    assert!(!world.case(2, "DECIDE", "NO_MATCH").await);
    let open = "SELECT count(*) FROM risk.case_file WHERE state = 'open'";
    assert_eq!(world.db.ask(open), "1");
}
