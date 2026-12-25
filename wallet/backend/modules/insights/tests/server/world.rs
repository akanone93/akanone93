// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, with the module over it.

use std::sync::Arc;

use insights::{Entry, InsightModule, Sample, Settings, Source, Synced};
use kit_contract::testing::{OTHER_PERSON, PERSON};
use kit_db::Context;
use kit_ids::{FixedClock, Instant, PartyId};
use kit_money::Currency;
use kit_testdb::TestDb;

use crate::others::{Named, StandIn, entry, rules};

pub(crate) const NOW: &str = "2026-12-15T09:00:00.000Z";

#[derive(Clone)]
pub(crate) struct World {
    pub(crate) db: Arc<TestDb>,
    pub(crate) others: Arc<StandIn>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) module: InsightModule,
}

pub(crate) fn person() -> PartyId {
    PartyId::parse(PERSON).unwrap()
}

pub(crate) fn other() -> PartyId {
    PartyId::parse(OTHER_PERSON).unwrap()
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = Arc::new(TestDb::new(insights::MIGRATIONS).await);
        let others = Arc::new(StandIn::new());
        let clock = Arc::new(FixedClock::new(Instant::parse(NOW).unwrap()));
        let settings = Self::settings();
        let module = InsightModule::new(clock.clone(), settings, others.clone(), &[7; 32]).unwrap();
        let module = joined(module, &others);
        let world = Self {
            db,
            others,
            clock,
            module,
        };
        let sample = Sample {
            entry: entry(1, 100, "2026-12-01"),
            category: "other.uncategorised".to_owned(),
        };
        let mut context = world.context();
        world
            .module
            .admit_rules(&mut context, &[sample])
            .await
            .unwrap();
        world
    }

    /// The same world, whose module has other settings.
    pub(crate) fn changed(&self, change: impl FnOnce(&mut Settings)) -> Self {
        let mut settings = Self::settings();
        change(&mut settings);
        let mut world = self.clone();
        world.module =
            InsightModule::new(self.clock.clone(), settings, self.others.clone(), &[7; 32])
                .unwrap();
        world.module = joined(world.module, &self.others);
        world
    }

    fn settings() -> Settings {
        let mut settings = Settings::new(Currency::parse("XAF").unwrap());
        settings.rules = rules();
        settings
    }

    /// The person consents and the history is read to its end.
    pub(crate) async fn synced(&self, history: Vec<Entry>) {
        self.others.said().history.extend(history);
        let mut context = self.context();
        let done = self.module.sync(&mut context, person(), 20).await.unwrap();
        assert_eq!(done, Synced::Complete);
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("insight", "stf_1")
    }

    /// The first column of the first row, as the administrator.
    pub(crate) fn one(&self, question: &str) -> String {
        self.db.ask(question)
    }

    /// Writes with the rights of the module, as a taken-over program would.
    pub(crate) fn as_module(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'insight.Test', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE insight_write";
        self.db
            .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"])
    }

    pub(crate) fn events(&self, name: &str) -> String {
        self.one(&format!(
            "SELECT count(*) FROM insight.kit_outbox WHERE kind LIKE '%.{name}.%'"
        ))
    }

    pub(crate) fn state(&self, party: &str) -> String {
        self.one(&format!(
            "SELECT coalesce(max(state), 'none') FROM insight.status WHERE party_id = '{party}'"
        ))
    }
}

/// An answer that is kept for a key: a result of a person without any other table.
pub(crate) fn a_result(party: &str, number: i64, key: &str) -> String {
    format!(
        "SELECT insight.hold('{party}', {number});
         INSERT INTO insight.request (caller, operation, key, content, answer, party_id, consent_no)
         VALUES ('customer:{party}', 'SetBudget', '{key}', repeat('a', 64), '{{}}', '{party}', {number})"
    )
}

/// The refusal of a result without consent.
pub(crate) fn no_consent(done: Result<String, String>) {
    let said = done.unwrap_err();
    assert!(
        said.contains("WC003") || said.contains("no consent holds for these results"),
        "{said}"
    );
    assert!(said.contains("no consent holds"), "{said}");
}

fn joined(mut module: InsightModule, others: &Arc<StandIn>) -> InsightModule {
    for source in Source::ALL {
        module = module.joined(source, Arc::new(Named(source, others.clone())));
    }
    module
}
