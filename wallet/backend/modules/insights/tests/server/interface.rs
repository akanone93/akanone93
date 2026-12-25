// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations as the request layer calls them, and the suite of the interface against the
//! real module.

use core::future::{Future, ready};

use insights::{
    CASES, Consented, Counterparty, Entry, EntryKind, InsightApi, InsightError, OPERATIONS, op,
};
use kit_contract::suite::Bench;
use kit_contract::testing::{Ask, OTHER_PERSON, PERSON};
use kit_contract::{Body, Call, Caller, Door, Halted, Operation, Refusal, UuidText, enter, leave};
use kit_db::{Cause, DbError};
use kit_errors::GeneralError;
use serde_json::Value;

use crate::others::{ACCOUNT, entry};
use crate::world::{World, other, person};

macro_rules! reads {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let done = $world
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&done?))
    }};
}

enum Stop {
    Refused(Refusal<InsightError>),
    Database,
}

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

/// The change stands in the transaction of the caller, which a refusal takes back.
macro_rules! writes {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let module = &$world.module;
        let mut context = $world.context();
        let outcome = context
            .transaction_boxed(
                Cause::operation(concat!("insight.", stringify!($op))),
                |tx| {
                    let (admitted, request) = (&admitted, request.clone());
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, request).await;
                        done.map_err(Stop::Refused)
                    })
                },
            )
            .await;
        match outcome {
            Ok(answer) => Ok(leave(&answer)),
            Err(Stop::Refused(refusal)) => Err(refusal.into()),
            Err(Stop::Database) => {
                let error = GeneralError::StoppedForSafety;
                Err(Refusal::<InsightError>::from(error).into())
            }
        }
    }};
}

impl Door for World {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        match name {
            "GetOverview" => reads!(self, call, request, GetOverview, get_overview),
            "GetSpending" => reads!(self, call, request, GetSpending, get_spending),
            "Export" => reads!(self, call, request, Export, export),
            "ListBudgets" => reads!(self, call, request, ListBudgets, list_budgets),
            "ListRecurring" => reads!(self, call, request, ListRecurring, list_recurring),
            "GetForecast" => reads!(self, call, request, GetForecast, get_forecast),
            "GetYearSummary" => reads!(self, call, request, GetYearSummary, get_year_summary),
            "GetQuality" => reads!(self, call, request, GetQuality, get_quality),
            "GetCreditScore" => reads!(self, call, request, GetCreditScore, get_credit_score),
            "SetCategory" => writes!(self, call, request, SetCategory, set_category),
            "SetBudget" => writes!(self, call, request, SetBudget, set_budget),
            "DeleteBudget" => writes!(self, call, request, DeleteBudget, delete_budget),
            "SetRecurring" => writes!(self, call, request, SetRecurring, set_recurring),
            "Recalculate" => writes!(self, call, request, Recalculate, recalculate),
            _ => Err(Refusal::<InsightError>::from(GeneralError::NotFound).into()),
        }
    }
}

impl World {
    /// One call; the answer, or the code of the refusal.
    pub(crate) async fn call_as(
        &self,
        ask: &Ask,
        name: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call = ask.call().unwrap().with_key(key);
        match self.call(&call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    /// A call of the person.
    pub(crate) async fn ask(&self, name: &str, key: u32, request: Value) -> Result<Value, String> {
        self.call_as(&caller(name, Caller::Customer), name, key, request)
            .await
    }
}

/// Operations of the later order; the list only gets shorter.
const LATER: [&str; 1] = ["Recalculate"];

/// Entry `e1`, a payment of 1000, and `e2`, cash of 500; budgets `b1` and `b2`; and an entry
/// and a budget of another person.
async fn situation(given: &str) -> World {
    let world = World::new().await;
    let mut context = world.context();
    if given == "no consent" {
        world.others.said().consent = Some(Consented::No);
        return world;
    }
    if given == "building" {
        world
            .module
            .consent_given(&mut context, person())
            .await
            .unwrap();
        return world;
    }
    let shop = |n: &str, amount: i64| Entry {
        id: format!("019b0000-0000-7000-8000-0000000000{n}"),
        counterparty: Some(Counterparty::Party(other())),
        merchant_category: Some("5411".to_owned()),
        ..entry(0, amount, "2026-12-01")
    };
    let cash = Entry {
        kind: EntryKind::CashWithdrawal,
        counterparty: None,
        ..shop("e2", 500)
    };
    world.synced(vec![shop("e1", 1000), cash]).await;
    // The entry of the other person.
    world.others.said().history = vec![shop("f1", 100)];
    world.module.sync(&mut context, other(), 5).await.unwrap();
    world.others.said().accounts = Some(vec![crate::others::account(ACCOUNT, 1000)]);
    seed_view(
        &world,
        if given == "view used" {
            "2026-12-01"
        } else {
            "2026-11-01"
        },
    );
    {
        let mut said = world.others.said();
        said.bureau_consent = Some(given != "no bureau consent");
        said.report = (given != "bureau down").then(crate::score::report);
    }
    seed_recurring(&world, "c1", PERSON);
    seed_recurring(&world, "f3", OTHER_PERSON);
    seed_budget(&world, "b1", PERSON, "transport");
    seed_budget(&world, "b2", PERSON, "leisure");
    seed_budget(&world, "f2", OTHER_PERSON, "leisure");
    if given == "a budget" {
        seed_budget(&world, "b3", PERSON, "food.groceries");
    }
    world
}

fn seed_budget(world: &World, id: &str, party: &str, category: &str) {
    world.one(&format!(
        "ALTER TABLE insight.budget DISABLE TRIGGER USER;
         INSERT INTO insight.budget (id, party_id, consent_no, category, currency, amount, period,
             start_day, carry_over, state, created_on, cause_id)
         VALUES ('019b0000-0000-7000-8000-0000000000{id}', '{party}', 0, '{category}', 'XAF',
             1000, 'month', 1, false, 'active', '2026-12-01', gen_random_uuid());
         ALTER TABLE insight.budget ENABLE TRIGGER USER"
    ));
}

fn seed_recurring(world: &World, id: &str, party: &str) {
    world.one(&format!(
        "ALTER TABLE insight.recurring DISABLE TRIGGER USER;
         INSERT INTO insight.recurring (id, party_id, consent_no, receiver_key, currency, every,
             account_id, usual_amount, last_date, next_date, state, cause_id)
         VALUES ('019b0000-0000-7000-8000-0000000000{id}', '{party}', 0, '{OTHER_PERSON}', 'XAF',
             'month', '{ACCOUNT}', 9900, '2026-12-01', '2026-12-31', 'detected',
             gen_random_uuid());
         ALTER TABLE insight.recurring ENABLE TRIGGER USER"
    ));
}

fn seed_view(world: &World, month: &str) {
    world.one(&format!(
        "ALTER TABLE insight.score_view DISABLE TRIGGER USER;
         INSERT INTO insight.score_view (caller, key, content, party_id, consent_no, month, state,
             asked_at, allowed, score, scale, as_of, factor_codes, cause_id)
         VALUES ('earlier', '00000000-0000-4000-8000-00000000000a', repeat('a', 64),
             '{PERSON}', 0, '{month}', 'shown', '{month}T10:00:00Z', 1, 500, 1000,
             '2026-12-01', 'history', gen_random_uuid());
         ALTER TABLE insight.score_view ENABLE TRIGGER USER"
    ));
}

/// The rows that a change of a customer moves.
fn changes(world: &World) -> usize {
    let sum = world.one(
        "SELECT (SELECT coalesce(sum(etag), 0) FROM insight.entry)
            + (SELECT coalesce(sum(etag), 0) FROM insight.budget)
            + (SELECT count(*) FROM insight.recurring WHERE state <> 'detected')
            + (SELECT count(*) FROM insight.score_view WHERE state = 'shown')",
    );
    sum.trim().parse().unwrap()
}

struct Real;

struct Staged {
    world: World,
    before: usize,
}

impl Door for Staged {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        self.world.call(call, name, request).await
    }
}

impl Bench for Real {
    type Door = Staged;

    fn stage(&self, given: &str) -> impl Future<Output = Staged> + Send {
        let given = given.to_owned();
        async move {
            let world = situation(&given).await;
            let before = changes(&world);
            Staged { world, before }
        }
    }

    fn effects(&self, door: &Staged) -> impl Future<Output = usize> + Send {
        ready(changes(&door.world) - door.before)
    }
}

// Verifies: DLV-004, DLV-006, INS-007.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite_and_the_later_operations_are_off() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let later: Vec<String> = cases
        .iter()
        .filter(|case| LATER.contains(&case["operation"].as_str().unwrap()))
        .map(|case| format!("{}: ", case["name"].as_str().unwrap()))
        .chain(LATER.iter().map(|name| format!("insight.{name}: ")))
        .collect();
    let mut findings = Box::pin(insights::suite::run(&Real)).await;
    findings.retain(|finding| !later.iter().any(|name| finding.starts_with(name)));
    assert!(findings.is_empty(), "{}", findings.join("\n"));
    let world = World::new().await;
    for name in LATER {
        let case = cases
            .iter()
            .find(|c| c["operation"] == name && c.get("answer").is_some())
            .unwrap();
        let operation = Operation::find(OPERATIONS, name).unwrap();
        let ask = Ask::by(operation, operation.access.first().unwrap());
        let done = world.call_as(&ask, name, 1, case["request"].clone()).await;
        assert_eq!(done, Err("WLT-0013".to_owned()), "{name}");
    }
}

pub(crate) fn caller(name: &str, kind: Caller) -> Ask {
    let operation = Operation::find(OPERATIONS, name).unwrap();
    Ask::new(operation, kind).unwrap()
}
