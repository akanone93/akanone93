// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use std::sync::Arc;

use agents::AgentModule;
use kit_contract::testing::Ask;
use kit_contract::{Approval, Body, Call, Caller, Door, Halted, Operation, UuidText};
use kit_db::Context;
use kit_ids::{FixedClock, SeededRandom};
use kit_testdb::TestDb;
use serde_json::Value;

use crate::outside::Fake;
use crate::seed;

/// The signed-in person of the samples.
pub(crate) const ME: &str = kit_contract::testing::PERSON;

pub(crate) type Done = Result<Value, String>;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) outside: Fake,
    pub(crate) module: AgentModule<Fake>,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(agents::MIGRATIONS).await;
        let outside = Fake::default();
        let module = AgentModule::new(
            outside.clone(),
            Arc::new(FixedClock::new(seed::now())),
            Arc::new(SeededRandom::new(7)),
        );
        Self {
            db,
            outside,
            module,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("agents", "stf_1")
    }

    /// Rows that a second effect of a repeat would add to.
    pub(crate) fn effects(&self) -> usize {
        let count = self.db.ask("SELECT count(*) FROM agents.request");
        count.parse().unwrap()
    }

    pub(crate) async fn send(&self, ask: Ask, name: &str, key: u32, request: Value) -> Done {
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call = ask.call().unwrap().with_key(key);
        self.answer(&call, name, request).await
    }

    /// The caller of this kind with this approval.
    pub(crate) fn ask(name: &str, caller: Caller, approval: &[Approval]) -> Ask {
        let operation = Operation::find(agents::OPERATIONS, name).unwrap();
        let ask = Ask::new(operation, caller).unwrap();
        if approval.is_empty() {
            ask
        } else {
            ask.showing(approval)
        }
    }

    async fn answer(&self, call: &Call, name: &str, request: Value) -> Done {
        match self.call(call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    /// The signed-in agent.
    pub(crate) async fn agent_does(&self, name: &str, key: u32, request: Value) -> Done {
        let operation = Operation::find(agents::OPERATIONS, name).unwrap();
        let access = operation
            .access
            .iter()
            .find(|a| a.caller == Caller::Agent)
            .unwrap();
        self.send(Ask::by(operation, access), name, key, request)
            .await
    }
}
