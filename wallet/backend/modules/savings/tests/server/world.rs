// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use core::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::Location;
use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Approval, Body, Caller, Door, Halted, Operation, UuidText};
use kit_db::Context;
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::{FixedClock, Instant, PartyId, SavingsGroupId, SavingsId, SeededRandom};
use kit_testdb::TestDb;
use savings::{OPERATIONS, SavingsModule};
use serde_json::{Value, json};

use crate::outside::Fake;

/// Stops the program at the boundary that was chosen, once.
#[derive(Default)]
pub(crate) struct Stop(pub(crate) AtomicI64);

impl Watch for Stop {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        if self.0.fetch_sub(1, Ordering::SeqCst) == 1 {
            panic!("stopped at {} {}", boundary.flow, boundary.step);
        }
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: SavingsModule<Fake>,
    pub(crate) stop: Arc<Stop>,
    before: AtomicUsize,
}

fn bytes(uuid: &str) -> [u8; 16] {
    let plain = uuid.replace('-', "");
    u128::from_str_radix(&plain, 16).unwrap().to_be_bytes()
}

/// Every test ends with this look at its events: each one names who is told, and only people of
/// the goal, the deposit, the policy, the claim or the group that it is about.
impl Drop for World {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let people = self.db.ask(
            "SELECT string_agg(DISTINCT concat_ws(' ', id, party), ';') FROM (
                SELECT id, owner_party FROM savings.goal
                UNION ALL SELECT id, controller_party FROM savings.goal
                UNION ALL SELECT r.id, g.owner_party FROM savings.rule AS r
                    JOIN savings.goal AS g ON g.id = r.goal_id
                UNION ALL SELECT r.id, g.controller_party FROM savings.rule AS r
                    JOIN savings.goal AS g ON g.id = r.goal_id
                UNION ALL SELECT id, owner_party FROM savings.deposit
                UNION ALL SELECT id, holder_party FROM savings.policy
                UNION ALL SELECT c.id, p.holder_party FROM savings.claim AS c
                    JOIN savings.policy AS p ON p.id = c.policy_id
                UNION ALL SELECT group_id, party_id FROM savings.member
            ) AS of (id, party) WHERE party IS NOT NULL",
        );
        let mut known: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (id, party) in people.split(';').filter_map(|pair| pair.split_once(' ')) {
            let party = PartyId::from_bytes(bytes(party)).unwrap().to_string();
            let mut names = vec![id.to_owned()];
            names.extend(SavingsId::from_bytes(bytes(id)).map(|id| id.to_string()));
            names.extend(SavingsGroupId::from_bytes(bytes(id)).map(|id| id.to_string()));
            for name in names {
                known.entry(name).or_default().insert(party.clone());
            }
        }
        let events = self.db.ask(
            "SELECT coalesce(json_agg(data::json), '[]') FROM savings.kit_outbox
             WHERE kind NOT LIKE 'savings.rateChanged%' AND data::jsonb->>'partyId' IS NULL",
        );
        let events: Vec<Value> = serde_json::from_str(&events).unwrap();
        // A guardian until the full age is no longer in the goal.
        let wards = self.module.outside().state().wards.clone();
        for event in events {
            let about = [
                "ruleId",
                "goalId",
                "subjectId",
                "depositId",
                "policyId",
                "claimId",
            ];
            let about = about
                .iter()
                .chain(&["groupId"])
                .find_map(|key| event[key].as_str());
            let told = event["partyIds"].as_array().cloned().unwrap_or_default();
            assert!(!told.is_empty(), "nobody is told: {event}");
            for party in told {
                let party = party.as_str().unwrap();
                let people = &known[about.unwrap()];
                let guards = |(guardian, child): &(String, String)| {
                    guardian == party && people.contains(child)
                };
                let belongs = people.contains(party) || wards.iter().any(guards);
                assert!(belongs, "a stranger is told: {event}");
            }
        }
    }
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(savings::MIGRATIONS).await;
        let start = Instant::from_unix_millis(1_796_116_504_120).unwrap();
        let mut module = SavingsModule::new(
            Fake::default(),
            Arc::new(FixedClock::new(start)),
            Arc::new(SeededRandom::new(7)),
        );
        let stop = Arc::new(Stop::default());
        module.watched_by(Boundaries::watched(stop.clone()));
        let before = AtomicUsize::new(0);
        Self {
            db,
            module,
            stop,
            before,
        }
    }

    /// What the situation held before the first call.
    pub(crate) fn mark(&self, effects: usize) {
        self.before.store(effects, Ordering::SeqCst);
    }

    pub(crate) fn marked(&self) -> usize {
        self.before.load(Ordering::SeqCst)
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("savings", "stf_1")
    }

    pub(crate) async fn send(&self, ask: Ask, name: &str, key: u32, request: Value) -> Done {
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call = ask.call().unwrap().with_key(key);
        match self.call(&call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    /// The signed-in person of the samples.
    pub(crate) async fn me(&self, name: &str, key: u32, request: Value) -> Done {
        let ask = Ask::new(operation(name), Caller::Customer).unwrap();
        self.send(ask, name, key, request).await
    }

    /// The same person with an approval.
    pub(crate) async fn approved(&self, name: &str, key: u32, request: Value) -> Done {
        let ask = Ask::new(operation(name), Caller::Customer).unwrap();
        self.send(ask.showing(&[Approval::Approve]), name, key, request)
            .await
    }

    /// Another signed-in person.
    pub(crate) async fn stranger(&self, name: &str, key: u32, request: Value) -> Done {
        let ask = Ask::new(operation(name), Caller::Customer)
            .unwrap()
            .another();
        self.send(ask, name, key, request).await
    }

    /// A goal of the signed-in person with a lock or none; returns its ID and its pot.
    pub(crate) async fn goal(&self, key: u32, extra: Value) -> (String, String) {
        let mut request = goal_request();
        for (name, value) in extra.as_object().unwrap() {
            request[name] = value.clone();
        }
        let answer = self.me("CreateGoal", key, request).await.unwrap();
        let text = |name: &str| answer["goal"][name].as_str().unwrap().to_owned();
        (text("id"), text("potWalletId"))
    }

    /// Money that a completed movement has put into the pot.
    pub(crate) fn fill(&self, pot: &str, units: i64) {
        let pot = kit_ids::WalletId::parse(pot).unwrap();
        self.module.outside().state().add_money(pot, units);
    }
}

pub(crate) type Done = Result<Value, String>;

pub(crate) fn operation(name: &str) -> &'static Operation {
    Operation::find(OPERATIONS, name).unwrap()
}

pub(crate) fn money(units: i64) -> Value {
    json!({"currencyCode": "XAF", "minorUnits": units.to_string()})
}

pub(crate) fn goal_request() -> Value {
    json!({
        "nameRef": "nte_01m8qedc00e008000000000001",
        "pictureCode": "sample",
        "target": money(5000),
        "lockUntilTarget": false,
        "productCode": "sample"
    })
}
