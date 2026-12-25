// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Body, Caller, Halted, Operation};
use kit_db::Context;
use kit_ids::{FixedClock, Instant};
use kit_testdb::TestDb;
use lending::{LendingModule, OPERATIONS, Parts};
use serde_json::{Value, json};

use crate::fakes::Fakes;
use crate::suite::dispatch;

/// 2026-12-01T09:00:00.000Z.
const NOW: i64 = 1_796_115_600_000;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) outside: Fakes,
    pub(crate) module: LendingModule,
}

/// The answer as JSON, or the code of the refusal.
pub(crate) type Answer = Result<Value, String>;

pub(crate) fn code_of(refused: &Halted) -> String {
    match refused {
        Halted::Refused(refused) => refused.failure.code().to_string(),
        Halted::Unknown(_) => "unknown".to_owned(),
    }
}

pub(crate) fn operation(name: &str) -> &'static Operation {
    OPERATIONS.iter().find(|o| o.name == name).unwrap()
}

impl World {
    pub(crate) async fn empty() -> Self {
        let db = TestDb::new(lending::MIGRATIONS).await;
        let outside = Fakes::default();
        let clock = Arc::new(FixedClock::new(Instant::from_unix_millis(NOW).unwrap()));
        let module = LendingModule::new(Parts {
            catalogue: Arc::new(outside.clone()),
            parties: Arc::new(outside.clone()),
            stores: Arc::new(outside.clone()),
            clock,
        });
        Self {
            db,
            outside,
            module,
        }
    }

    pub(crate) async fn staged(given: &str) -> Self {
        let world = Self::empty().await;
        if given == "the person is not active" {
            let person = crate::fakes::PERSON;
            world.outside.change_facts(person, |f| f.active = false);
        }
        world
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("lending", "stf_1")
    }

    /// What the database holds: kept answers.
    pub(crate) fn stored(&self) -> usize {
        let count = self.db.ask("SELECT count(*) FROM lending.request");
        count.parse().unwrap()
    }

    /// Everything that a call can change, in one text.
    pub(crate) fn picture(&self) -> String {
        self.db.ask(
            "SELECT (SELECT count(*) FROM lending.request)::text || '/' || \
             (SELECT coalesce(string_agg(e::text, ';' ORDER BY e.reference), '') \
              FROM lending.exposure AS e)",
        )
    }

    /// One call of the person of the samples, or of somebody else, with a key of its own.
    pub(crate) async fn call_as(&self, ask: Ask, name: &str, request: Value) -> Answer {
        let call = ask.call().unwrap();
        let outcome = dispatch(self, &call, name, Body::new(request)).await;
        match outcome {
            Ok(body) => Ok(body.into_value()),
            Err(halted) => Err(code_of(&halted)),
        }
    }

    pub(crate) async fn call(&self, name: &str, request: Value) -> Answer {
        let ask = Ask::new(operation(name), Caller::Customer).unwrap();
        self.call_as(ask, name, request).await
    }

    /// The codes of the products that are listed.
    pub(crate) async fn listed(&self) -> Vec<String> {
        let answer = self.call("ListProducts", json!({})).await.unwrap();
        let products = answer["products"].as_array().cloned().unwrap_or_default();
        products
            .iter()
            .map(|p| p["code"].as_str().unwrap().to_owned())
            .collect()
    }
}

const CAUSE: &str = "SELECT kit.open_cause('by-hand', sha256('a'), 'lending.Test', \
     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

impl World {
    fn refused_as(&self, role: Option<&str>, statement: &str) -> String {
        let role = role.map_or_else(
            || "SELECT 1".to_owned(),
            |role| format!("SET LOCAL ROLE {role}"),
        );
        let statements = ["BEGIN", CAUSE, &role, statement, "COMMIT"];
        self.db.psql("postgres", &statements).unwrap_err()
    }

    /// Why the database refuses a statement of the role of the module.
    pub(crate) fn by_the_module(&self, statement: &str) -> String {
        self.refused_as(Some("lending_write"), statement)
    }

    /// Why the database refuses a statement even of the owner of the tables.
    pub(crate) fn by_owner_refused(&self, statement: &str) -> String {
        self.refused_as(None, statement)
    }
}
