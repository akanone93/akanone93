// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use core::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::panic::Location;
use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Approval, Body, Caller, Door, Halted, Operation, UuidText};
use kit_db::Context;
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::{FixedClock, Instant, SeededRandom};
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
