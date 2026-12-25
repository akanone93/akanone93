// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, with the module over it and
//! the rows that a test starts from.

use std::sync::Arc;

use kit_contract::testing::{Ask, COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{Approval, Body, Call, Caller, Door, Halted, Operation, UuidText};
use kit_db::{Cause, Context};
use kit_ids::{FixedClock, SeededRandom};
use kit_ids::{Instant, MiniAppId, PartnerId, PartyId};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use marketplace::{Fault, MarketModule, OPERATIONS, Settings};
use serde_json::{Value, json};

use crate::others::Others;

pub(crate) const NUMBER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const NOW: &str = "2026-12-01T09:15:04.120Z";

pub(crate) fn id(prefix: &str, end: &str) -> String {
    format!("{prefix}_01jv000000e0080000000000{end}")
}

pub(crate) fn art(letter: char) -> String {
    letter.to_string().repeat(64)
}

pub(crate) fn app(end: &str) -> MiniAppId {
    MiniAppId::parse(&id("mna", end)).unwrap()
}

pub(crate) fn partner(end: &str) -> PartnerId {
    PartnerId::parse(&id("ptn", end)).unwrap()
}

#[derive(Clone)]
pub(crate) struct World {
    pub(crate) db: Arc<TestDb>,
    pub(crate) others: Arc<Others>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) module: MarketModule,
}

pub(crate) fn settings() -> Settings {
    let currency = Currency::parse("XAF").unwrap();
    let mut settings = Settings::new(Money::new(currency, 100_000));
    settings.test_addresses = vec!["https://test.example".to_owned()];
    settings.capabilities = vec!["camera".to_owned()];
    settings
}

impl World {
    /// Nothing but the schema.
    pub(crate) async fn empty() -> Self {
        let db = Arc::new(TestDb::new(marketplace::MIGRATIONS).await);
        let others = Arc::new(Others::new());
        let clock = Arc::new(FixedClock::new(Instant::parse(NOW).unwrap()));
        let random = Arc::new(SeededRandom::new(7));
        let (outside, company) = (others.clone(), others.clone());
        let module =
            MarketModule::new(clock.clone(), random, settings(), outside, company).unwrap();
        Self {
            db,
            others,
            clock,
            module,
        }
    }

    /// Two active partners, each with a live mini app; the first has a second mini app that
    /// was never published.
    pub(crate) async fn new() -> Self {
        let world = Self::empty().await;
        world.run(&[
            partner_rows("0a", COMPANY, "active"),
            partner_rows("0g", OTHER_PERSON, "active"),
            app_rows("0a", "0a"),
            app_rows("0g", "0g"),
            app_rows("0h", "0a"),
            world.version_rows("0a", 1, "live", &art('a')),
            world.version_rows("0g", 1, "live", &art('c')),
            world.version_rows("0h", 1, "draft", &art('e')),
        ]);
        world
    }

    /// Writes rows past the rules, as the administrator: only a test starts in the middle.
    pub(crate) fn seed(&self, table: &str, statement: &str) {
        self.run(&[past_the_rules(table, statement)]);
    }

    fn run(&self, statements: &[String]) {
        let _ = self.db.ask(&statements.join(" "));
    }

    pub(crate) fn add_partner(&self, end: &str, party: &str, state: &str) {
        self.run(&[partner_rows(end, party, state)]);
    }

    pub(crate) fn add_version(&self, end: &str, number: u32, state: &str, artifact: &str) {
        self.run(&[self.version_rows(end, number, state, artifact)]);
    }

    /// A version in this state with everything that the state has behind it.
    fn version_rows(&self, end: &str, number: u32, state: &str, artifact: &str) -> String {
        let app = id("mna", end);
        let sent = !matches!(state, "draft");
        let reviewed = matches!(state, "approved" | "rolling_out" | "live" | "stopped");
        let rolled = matches!(state, "rolling_out" | "live" | "stopped");
        let checks = if sent {
            "{signature,address_list,forbidden_calls,size,performance,accessibility}"
        } else {
            "{}"
        };
        let items = if reviewed {
            "{security:pass,privacy:pass,texts:pass,prices:pass,accessibility:pass,\
              content:pass,performance:pass,age:pass}"
        } else {
            "{}"
        };
        let or_null = |yes: bool, value: String| if yes { value } else { "NULL".to_owned() };
        let share = match state {
            "rolling_out" => 10_000,
            "live" | "stopped" => 1_000_000,
            _ => 0,
        };
        self.others
            .said()
            .served
            .insert((app.clone(), number), artifact.to_owned());
        past_the_rules(
            "market.version",
            &format!(
                "INSERT INTO market.version (mini_app_id, number, revision, state, artifact,
                    scopes, capabilities, addresses, age_limit, categories, opening_hours,
                    submitted_by, checks, reviewer, second_reviewer, checklist, rollout_share,
                    rollout_steps, step_seconds, step_since, cause_id)
                 VALUES ('{app}', {number}, 1, '{state}', '{artifact}', '{{name}}', '{{}}',
                    '{{https://shop.example}}', 0, '{{}}', '[]', {}, '{checks}', {}, {},
                    '{items}', {share}, {}, {}, {}, gen_random_uuid())",
                or_null(sent, format!("'{PERSON}'")),
                or_null(reviewed, format!("'{}'", id("stf", "0m"))),
                or_null(reviewed, format!("'{}'", id("stf", "0n"))),
                or_null(rolled, "'{10000,100000,500000,1000000}'".to_owned()),
                or_null(rolled, "86400".to_owned()),
                or_null(rolled, "transaction_timestamp()".to_owned()),
            ),
        )
    }

    /// An access of the person to the first partner that is already exchanged, and one code
    /// `tok-1` of it that is not yet used.
    pub(crate) fn granted(&self) {
        let (partner, app) = (id("ptn", "0a"), id("mna", "0a"));
        let number = NUMBER;
        self.seed(
            "market.access",
            &format!(
                "INSERT INTO market.access (party_id, partner_id, customer_no, cause_id)
                 VALUES ('{PERSON}', '{partner}', '{number}', gen_random_uuid())"
            ),
        );
        self.seed(
            "market.access_scope",
            &format!(
                "INSERT INTO market.access_scope (party_id, partner_id, mini_app_id, scope,
                    consent_ref, exchanged_at, cause_id)
                 VALUES ('{PERSON}', '{partner}', '{app}', 'name', 'cns.name',
                    transaction_timestamp(), gen_random_uuid())"
            ),
        );
        self.seed(
            "market.access_code",
            &format!(
                "INSERT INTO market.access_code (code_hash, party_id, partner_id, mini_app_id,
                    version, scopes, request_key, content, expires_at, cause_id)
                 VALUES (encode(sha256('tok-1'), 'hex'), '{PERSON}', '{partner}', '{app}', 1,
                    '{{name}}', '00000000-0000-4000-8000-000000000999', repeat('a', 64),
                    transaction_timestamp() + interval '1 hour', gen_random_uuid())"
            ),
        );
    }

    /// The same for a second person and a second code, `tok-2`.
    pub(crate) fn granted_to_another(&self) {
        let (partner, app) = (id("ptn", "0a"), id("mna", "0a"));
        let number = "b".repeat(26);
        for (table, statement) in [
            (
                "market.access",
                format!(
                    "INSERT INTO market.access (party_id, partner_id, customer_no,
                        deletion_state, deletion_asked_at, deletion_due_at, cause_id)
                     SELECT '{OTHER_PERSON}', partner_id, '{number}', deletion_state,
                        deletion_asked_at, deletion_due_at, gen_random_uuid()
                     FROM market.access"
                ),
            ),
            (
                "market.access_scope",
                format!(
                    "INSERT INTO market.access_scope (party_id, partner_id, mini_app_id, scope,
                        consent_ref, exchanged_at, cause_id)
                     VALUES ('{OTHER_PERSON}', '{partner}', '{app}', 'name', 'cns.name',
                        transaction_timestamp(), gen_random_uuid())"
                ),
            ),
            (
                "market.access_code",
                format!(
                    "INSERT INTO market.access_code (code_hash, party_id, partner_id,
                        mini_app_id, version, scopes, request_key, content, expires_at, cause_id)
                     VALUES (encode(sha256('tok-2'), 'hex'), '{OTHER_PERSON}', '{partner}',
                        '{app}', 1, '{{name}}', '00000000-0000-4000-8000-000000000998',
                        repeat('a', 64), transaction_timestamp() + interval '1 hour',
                        gen_random_uuid())"
                ),
            ),
        ] {
            self.seed(table, &statement);
        }
    }

    /// Lets the calling organisation be the partner `0g` from now on.
    pub(crate) fn as_second_partner(&self) {
        let set = |party: &str, end: &str| {
            let partner = id("ptn", end);
            format!("UPDATE market.partner SET party_id = '{party}' WHERE id = '{partner}'")
        };
        let spare = id("pty", "0z");
        self.seed("market.partner", &set(&spare, "0a"));
        self.seed("market.partner", &set(COMPANY, "0g"));
    }

    pub(crate) async fn customer_does(
        &self,
        name: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        self.ask(&caller(name, Caller::Customer), name, key, request)
            .await
    }

    /// Stops the first mini app as its partner does.
    pub(crate) fn stopped(&self) {
        let app = id("mna", "0a");
        self.seed(
            "market.mini_app",
            &format!("UPDATE market.mini_app SET stoppers = '{{{PERSON}}}' WHERE id = '{app}'"),
        );
        self.seed(
            "market.version",
            &format!(
                "UPDATE market.version SET state = 'stopped', stoppers = '{{{PERSON}}}',
                 stopped_with_app = true WHERE mini_app_id = '{app}' AND state = 'live'"
            ),
        );
    }

    /// Makes the running step of every rollout older, as if a day had passed.
    pub(crate) fn a_day_passes(&self) {
        self.seed(
            "market.version",
            "UPDATE market.version SET step_since = step_since - interval '25 hours'
             WHERE step_since IS NOT NULL",
        );
    }

    /// Writes with the rights of the module, as a changed program would.
    pub(crate) fn as_module(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'market.Test', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE market_write";
        self.db
            .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"])
    }

    /// The question every way into a mini app asks, for a version and a person.
    pub(crate) async fn may_use(&self, end: &str, version: u32) -> String {
        let (module, mini_app) = (&self.module, app(end));
        let person = PartyId::parse(PERSON).unwrap();
        let done = self
            .context()
            .transaction_boxed(Cause::operation("market.Test"), |tx| {
                Box::pin(async move { module.may_use(tx, person, mini_app, version).await })
            })
            .await;
        said(done)
    }

    pub(crate) async fn may_call(&self, origin: &'static str, function: &'static str) -> String {
        let (module, mini_app) = (&self.module, app("0a"));
        let person = PartyId::parse(PERSON).unwrap();
        let done = self
            .context()
            .transaction_boxed(Cause::operation("market.Test"), |tx| {
                Box::pin(async move {
                    module
                        .may_call(tx, person, mini_app, 1, origin, function)
                        .await
                })
            })
            .await;
        said(done)
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("market", "stf_1")
    }

    pub(crate) fn one(&self, question: &str) -> String {
        self.db.ask(question).trim().to_owned()
    }

    /// Rows of kit changes: what a second effect would add to.
    pub(crate) fn changes(&self) -> usize {
        self.one("SELECT count(*) FROM kit.changes")
            .parse()
            .unwrap()
    }

    /// Calls an operation as this caller with this approval and key; the answer, or the code.
    pub(crate) async fn ask(
        &self,
        ask: &Ask,
        name: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call: Call = ask.call().unwrap().with_key(key);
        match self.call(&call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    pub(crate) async fn partner_does(
        &self,
        name: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        self.ask(&caller(name, partner_side(name)), name, key, request)
            .await
    }

    pub(crate) async fn staff_do(
        &self,
        name: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        self.ask(&caller(name, Caller::Staff), name, key, request)
            .await
    }

    pub(crate) async fn customer_opens(&self, key: u32, end: &str) -> Result<Value, String> {
        let ask = caller("OpenMiniApp", Caller::Customer);
        self.ask(
            &ask,
            "OpenMiniApp",
            key,
            json!({ "miniAppId": id("mna", end) }),
        )
        .await
    }
}

pub(crate) fn operation(name: &str) -> &'static Operation {
    OPERATIONS.iter().find(|o| o.name == name).unwrap()
}

/// The first caller of this kind, with what the declaration asks for.
pub(crate) fn caller(name: &str, kind: Caller) -> Ask {
    let ask = Ask::new(operation(name), kind).unwrap();
    if kind == Caller::Staff && name == "StopMiniApp" {
        return ask.showing(&[Approval::Permission, Approval::Reason]);
    }
    ask
}

fn past_the_rules(table: &str, statement: &str) -> String {
    format!(
        "ALTER TABLE {table} DISABLE TRIGGER USER; {statement}; \
         ALTER TABLE {table} ENABLE TRIGGER USER;"
    )
}

/// A partner in this state, with its test customers.
fn partner_rows(end: &str, party: &str, state: &str) -> String {
    let partner = id("ptn", end);
    let approved = !matches!(state, "applied" | "checking");
    let staff = |e: &str| {
        if approved {
            format!("'{}'", id("stf", e))
        } else {
            "NULL".into()
        }
    };
    let time = if approved {
        "transaction_timestamp()"
    } else {
        "NULL"
    };
    let next = if approved {
        "transaction_timestamp() + interval '1 year'"
    } else {
        "NULL"
    };
    let stoppers = if state == "suspended" {
        "{system}"
    } else {
        "{}"
    };
    let partner_row = past_the_rules(
        "market.partner",
        &format!(
            "INSERT INTO market.partner (id, party_id, state, contract_ref, dpa_ref,
                incident_contacts_ref, bank_account_ref, approved_by, approved_second,
                reviewed_at, next_review, changed_by, stoppers, reason_code, cause_id)
             VALUES ('{partner}', '{party}', '{state}', 'doc.contract', 'doc.dpa',
                'vault.contacts', 'vault.bank', {}, {}, {time}, {next}, 'system',
                '{stoppers}', 'seeded', gen_random_uuid())",
            staff("0m"),
            staff("0n")
        ),
    );
    let customers = past_the_rules(
        "market.test_customer",
        &format!(
            "INSERT INTO market.test_customer
             SELECT '{partner}', 'test-' || n, 'XAF', 100000, gen_random_uuid()
             FROM generate_series(1, 3) AS n"
        ),
    );
    partner_row + &customers
}

fn app_rows(end: &str, partner: &str) -> String {
    past_the_rules(
        "market.mini_app",
        &format!(
            "INSERT INTO market.mini_app (id, partner_id, kind, cause_id)
             VALUES ('{}', '{}', 'web', gen_random_uuid())",
            id("mna", end),
            id("ptn", partner)
        ),
    )
}

/// `ok`, or the refusal as it prints.
pub(crate) fn said<T>(done: Result<T, Fault>) -> String {
    done.map_or_else(|fault| format!("{fault:?}"), |_| "ok".to_owned())
}

/// The partner as a caller: an application is made in the business portal.
pub(crate) fn partner_side(name: &str) -> Caller {
    if name == "ApplyAsPartner" {
        Caller::Business
    } else {
        Caller::Partner
    }
}
