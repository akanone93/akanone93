// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, and the module over it.

use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, UuidText};
use kit_db::Context;
use kit_ids::CalendarDate;
use kit_testdb::TestDb;
use reach::format::Formats;
use reach::{
    BoardApproval, Configuration, LanguageEntry, Offering, ReachCalendar, ReachContractType,
    ReachDirection, ReachModule, UssdSettings, WindowProduct, WindowSettings,
};

pub(crate) const PERSON: &str = kit_contract::testing::PERSON;

/// The settings of a test.
#[derive(Clone)]
pub(crate) struct Settings {
    pub(crate) ussd: Option<UssdSettings>,
    pub(crate) languages: Vec<LanguageEntry>,
    pub(crate) window: WindowSettings,
}

pub(crate) fn product(code: &str, contract: ReachContractType) -> WindowProduct {
    let day = |text: &str| CalendarDate::parse(text).unwrap();
    WindowProduct {
        code: code.to_owned(),
        contract,
        window: "islamic".to_owned(),
        approval: Some(BoardApproval {
            reference: "doc_1".to_owned(),
            date: day("2026-01-01"),
            expiry: day("2027-01-01"),
        }),
        blocked_categories: vec!["alcohol".to_owned()],
    }
}

pub(crate) fn language(code: &str) -> LanguageEntry {
    LanguageEntry {
        code: code.to_owned(),
        script: "latn".to_owned(),
        direction: ReachDirection::LeftToRight,
        parent: None,
        binding: true,
        calendar: ReachCalendar::Gregorian,
        formats: Formats::default(),
    }
}

impl Settings {
    pub(crate) fn usual() -> Self {
        Self {
            ussd: Some(UssdSettings {
                channel_allowed: true,
                enabled: true,
                opt_in_required: false,
                session_limit_seconds: 120,
            }),
            languages: vec![language("en")],
            window: WindowSettings {
                offering: Offering::Window,
                products: vec![product("keep", ReachContractType::Safekeeping)],
                categories: vec!["food".to_owned(), "alcohol".to_owned()],
                today: CalendarDate::parse("2026-12-25").unwrap(),
            },
        }
    }
}

impl Configuration for Settings {
    fn ussd(&self) -> Option<UssdSettings> {
        self.ussd
    }

    fn languages(&self) -> Option<Vec<LanguageEntry>> {
        Some(self.languages.clone())
    }

    fn window(&self) -> Option<WindowSettings> {
        Some(self.window.clone())
    }
}

pub(crate) fn module(settings: Settings) -> ReachModule {
    ReachModule::new(Arc::new(settings))
}

/// A call of this caller with its own key.
pub(crate) fn call_of<O: Declared>(caller: Caller, key: u32, another: bool) -> Admitted<O> {
    let mut ask = Ask::new(O::OPERATION, caller).unwrap();
    if another {
        ask = ask.another();
    }
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

/// The ID of a party as the database holds it.
pub(crate) fn row_text(party: &str) -> String {
    let party: kit_ids::PartyId = party.parse().unwrap();
    kit_db::IdempotencyKey::of_row(kit_db::RowId::new(party.to_bytes())).to_string()
}

pub(crate) struct World {
    pub(crate) db: TestDb,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(reach::MIGRATIONS).await;
        Self { db }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("reach", "stf_1")
    }

    /// Writes as the role of the module.
    pub(crate) fn as_module(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'reach.SetPreferences', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE reach_write";
        let statements = ["BEGIN", cause, role, statement, "COMMIT"];
        self.db.psql("postgres", &statements)
    }

    /// A stored choice of USSD for a party.
    pub(crate) fn choose(&self, party: &str, choice: &str) {
        let id = row_text(party);
        let statement = format!(
            "INSERT INTO reach.preference AS p (party_id, ussd) VALUES ('{id}', {choice}) \
             ON CONFLICT (party_id) DO UPDATE SET ussd = excluded.ussd, version = p.version + 1"
        );
        self.as_module(&statement).unwrap();
    }

    pub(crate) fn count(&self, question: &str) -> usize {
        self.db.ask(question).parse().unwrap()
    }
}
