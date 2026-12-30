// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::testing::Ask;
use kit_contract::{Body, Call, Caller, Halted, Operation, UuidText};
use kit_db::Context;
use kit_ids::{FixedClock, Instant, SeededRandom};
use kit_testdb::TestDb;
use lending::{LendingModule, OPERATIONS, Parts};
use serde_json::{Value, json};

use crate::fakes::{Fakes, OTHER, PERSON, WALLET, assessment, policy};
use crate::suite::dispatch;

/// 2026-12-01T09:00:00.000Z.
const NOW: i64 = 1_796_115_600_000;

pub(crate) const GUARANTEE: &str = "01920000-0000-7000-8000-0000000000aa";

pub(crate) fn app(number: u8) -> String {
    format!("app_01m8qedc00e00800000000000{number}")
}

pub(crate) fn customer(name: &str) -> Ask {
    Ask::new(operation(name), Caller::Customer).unwrap()
}

fn keyed(call: Call, number: u32) -> Call {
    let key = format!("01890000-0000-7000-8000-{number:012x}");
    call.with_key(UuidText::parse(&key).unwrap())
}

pub(crate) struct World {
    keys: AtomicU32,
    pub(crate) db: Arc<TestDb>,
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
            codes: Arc::new(lending::CodeKey::new(&[7; 32]).unwrap()),
            catalogue: Arc::new(outside.clone()),
            parties: Arc::new(outside.clone()),
            stores: Arc::new(outside.clone()),
            consent: Arc::new(outside.clone()),
            risk: Arc::new(outside.clone()),
            bureau: Arc::new(outside.clone()),
            history: Arc::new(outside.clone()),
            notices: Arc::new(outside.clone()),
            reminders: Arc::new(outside.clone()),
            assess: Arc::new(outside.clone()),
            lender: Arc::new(outside.clone()),
            signals: Arc::new(outside.clone()),
            staff: Arc::new(outside.clone()),
            documents: Arc::new(outside.clone()),
            movements: Arc::new(outside.clone()),
            calendar: Arc::new(outside.clone()),
            random: Arc::new(SeededRandom::new(7)),
            clock,
        });
        Self {
            keys: AtomicU32::new(1000),
            db: Arc::new(db),
            outside,
            module,
        }
    }

    /// The situations of the sample cases. Each begins with a started application of the
    /// person of the samples and one of somebody else.
    pub(crate) async fn staged(given: &str) -> Self {
        let world = Self::empty().await;
        world.seed(1, PERSON);
        world.seed(2, OTHER);
        match given {
            "the person is not active" => {
                world.outside.change_facts(PERSON, |f| f.active = false);
            }
            "no consent for the bureau" => {
                world.outside.get().consents.insert("bureau_request", false);
            }
            "the limit is used up" => world.by_the_owner(&format!(
                "INSERT INTO lending.exposure VALUES ('lon_01m8qedc00e008000000000009', \
                 '{PERSON}', 'personal', 'XAF', 5000000, 'loan', gen_random_uuid())"
            )),
            "in review" => world.in_state(1, "review"),
            "refused" => {
                world.in_state(1, "refused");
                world.seed(9, PERSON);
                world.in_state(9, "refused");
            }
            "an own case" => {
                world.outside.get().related = Some(true);
                world.in_state(1, "review");
            }
            "above the role" => {
                world.outside.get().limit = Some(50_000);
                world.in_state(1, "review");
            }
            "previewed" => {
                world.offered(1, "true");
                world.seed_of(9, "second");
                world.offered(9, "true");
                world.viewed(1);
                world.viewed(9);
            }
            "a guarantee to answer" => world.invited("invite-1"),
            "no record to dispute" => world.loan(),
            "sent records" | "a disputed record" => {
                world.loan();
                let state = if given == "sent records" {
                    "sent"
                } else {
                    "disputed"
                };
                for period in ["2026-11", "2026-10"] {
                    world.by_the_owner(&format!(
                        "INSERT INTO lending.bureau_record VALUES ('lon_01m8qedc00e008000000000001', \
                         '{period}', 1, '{PERSON}', '{{}}', repeat('0', 64), '{state}', now(), NULL, \
                         now() + interval '20 days', NULL, gen_random_uuid())"
                    ));
                }
            }
            "an option proposed" => {
                world.loan();
                world.help("proposed", 2);
                world.by_the_owner("UPDATE lending.hardship SET approved_by = NULL");
            }
            "not a guarantor" => {
                world.invited("invite-1");
                world.outside.change_facts(PERSON, |f| f.age = Some(17));
            }
            "offered" => {
                world.offered(1, "true");
                world.seed_of(9, "second");
                world.offered(9, "true");
            }
            "too late to accept" => {
                world.offered(1, "true");
                world.by_the_owner(
                    "UPDATE lending.offer SET valid_until = now() - interval '1 second'",
                );
            }
            "accepted before opening" => world.offered(1, "false"),
            "another contract" => {
                world.offered(1, "true");
                world.by_the_owner("UPDATE lending.offer SET contract_hash = repeat('1', 64)");
            }
            "conditions changed" => {
                world.offered(1, "true");
                world
                    .outside
                    .change_terms(|terms| terms.products[0].version = 2);
            }
            _ => world.stage_loan(given),
        }
        world
    }

    /// A request for help with the first loan, as earlier work would have left it.
    pub(crate) fn help(&self, state: &str, version: u8) {
        let option = if state == "proposed" {
            "'longer_term', {version}, 100000, (SELECT schedule FROM lending.loan LIMIT 1), \
             'stf_2', 'stf_3'"
        } else {
            "NULL, NULL, NULL, NULL, NULL, NULL"
        };
        let option = option.replace("{version}", &version.to_string());
        self.by_the_owner(&format!(
            "INSERT INTO lending.hardship VALUES ('01920000-0000-7000-8000-000000000001', \
             'lon_01m8qedc00e008000000000001', 'income_lost', NULL, '{state}', '2026-12-08', \
             {option}, gen_random_uuid())"
        ));
    }

    /// The situations that begin with a loan.
    fn stage_loan(&self, given: &str) {
        let world = self;
        match given {
            "a loan" => world.loan(),
            "a cover product" => world.outside.change_terms(|terms| {
                let mut cover = crate::fakes::product("cover");
                cover.kind = lending::LendingProductKind::Cover;
                cover.term_unit = lending::LendingTermUnit::Days;
                cover.rhythm = lending::LendingRhythm::Single;
                (cover.term_min, cover.term_max) = (30, 30);
                (cover.amount_min, cover.amount_max) = (10_000, 100_000);
                cover.interest = lending::LendingInterestMethod::None;
                cover.yearly_rate = kit_money::Ppm::ZERO;
                (cover.fixed_fee, cover.fees) = (2_500, Vec::new());
                terms.products.push(cover);
            }),
            "a request is open" => {
                world.loan();
                world.help("requested", 2);
            }
            "an option approved" => {
                world.loan();
                world.help("proposed", 2);
            }
            "a later option approved" => {
                world.loan();
                world.by_the_owner(
                    "INSERT INTO lending.reschedule SELECT id, 2, 'prepayment', schedule, \
                     schedule, gen_random_uuid() FROM lending.loan",
                );
                world.help("proposed", 3);
            }
            "the lender does this" => {
                world.loan();
                world.at_lender();
                world
                    .outside
                    .change_terms(|terms| terms.capabilities.clear());
            }
            "two loans" => {
                world.loan();
                world.seed(3, PERSON);
                world.loan_of(3);
            }
            "too late to cancel" => {
                world.loan();
                world.by_the_owner("UPDATE lending.loan SET disbursed_on = '2026-11-01'");
            }
            "a loan in arrears" => {
                world.loan();
                world.by_the_owner("UPDATE lending.loan SET state = 'overdue'");
            }
            "an allowance" | "a held allowance" => {
                let state = if given == "a held allowance" {
                    "held"
                } else {
                    "booked"
                };
                world.by_the_owner(&format!(
                    "INSERT INTO lending.allowance VALUES ('2026-12-01', 'XAF', 100, \
                     CASE '{state}' WHEN 'held' THEN 100 ELSE 0 END, \
                     '[[\"current\",100,0]]', '{state}', NULL, NULL, gen_random_uuid())"
                ));
            }
            "the lender is down" => {
                world.loan();
                world.outside.change_terms(|terms| terms.connected = true);
            }
            "a closed loan" => {
                world.loan();
                world.by_the_owner(
                    "UPDATE lending.loan SET state = 'repaid', outstanding = 0 \
                     WHERE id = 'lon_01m8qedc00e008000000000001'",
                );
            }
            "more than settles" => {
                world.loan();
                world.by_the_owner("UPDATE lending.loan SET outstanding = 4");
            }
            "no part payment" => {
                world.loan();
                world.by_the_owner("UPDATE lending.loan SET penalty_due = 100");
                world
                    .outside
                    .change_terms(|terms| terms.products[0].partial_repayment = false);
            }
            _ => {}
        }
    }

    /// What a guarantor of an offered application is shown, as a preview would have left it,
    /// with a version hash of zeros as the samples name it.
    pub(crate) fn viewed(&self, number: u8) {
        let id = app(number);
        self.by_the_owner(&format!(
            "INSERT INTO lending.guarantee_view SELECT '{id}', 1, json_build_object(\
             'borrower_name', 'A*** B***', 'currency', 'XAF', 'amount', 100000, \
             'instalments', o.schedule, 'total_to_pay', 102000, 'yearly_cost', 268242, \
             'most_owed', 102000, 'asked_when_code', 'borrower_does_not_pay', \
             'withdraw_code', 'until_payout_is_sent', 'valid_until', \
             '2026-12-08T09:00:00.000Z', 'contract_ref', 'contract-1', 'guarantee_ref', \
             'guarantee-1')::text, repeat('0', 64), 102000, 102000, 0, \
             '[\"guarantee\",\"contract\"]', 'guarantee-1', gen_random_uuid() \
             FROM lending.offer AS o WHERE o.application_id = '{id}'"
        ));
    }

    /// An invitation of the other party to the person of the samples, who has looked at it
    /// two days ago.
    pub(crate) fn invited(&self, code: &str) {
        self.offered(2, "true");
        self.viewed(2);
        let kept = lending::CodeKey::new(&[7; 32]).unwrap().keeps(code);
        self.by_the_owner(&format!(
            "INSERT INTO lending.guarantee VALUES ('{GUARANTEE}', '{}', 1, '{OTHER}', '{OTHER}', \
             '{kept}', 'invited', '{PERSON}', now() - interval '2 days', \
             '[\"guarantee\",\"contract\"]', false, gen_random_uuid())",
            app(2)
        ));
    }

    /// An active loan of 100000 from application 1, in two instalments.
    pub(crate) fn loan(&self) {
        self.loan_of(1);
    }

    /// The loan of the fixture as one that a lender has made and keeps.
    pub(crate) fn at_lender(&self) {
        self.outside.change_terms(|terms| terms.connected = true);
        self.by_the_owner(
            "INSERT INTO lending.creation (loan_id, sent, state, provider_ref, lines, cause_id) \
             SELECT id, true, 'created', 'lender-1', schedule, gen_random_uuid() \
             FROM lending.loan WHERE id = 'lon_01m8qedc00e008000000000001'",
        );
    }

    /// The same from another application, with the number of its ID.
    pub(crate) fn loan_of(&self, number: u8) {
        self.offered(number, "true");
        self.by_the_owner(&format!(
            "UPDATE lending.application SET state = 'accepted' WHERE id = '{}'",
            app(number)
        ));
        self.by_the_owner(&format!(
            "INSERT INTO lending.loan SELECT 'lon_01m8qedc00e00800000000000{number}', a.id, 1, \
             a.borrower, a.party_id, a.product_code, 1, 'XAF', 100000, 100000, 2000, 51000, \
             a.payout_target, 30, o.schedule, 'active', 100000, 0, 0, 0, '2026-12-01', 0, 0, \
             '2026-12-01', 'mov_01m8qedc00e00800000000001{number}', NULL, true, 'off', NULL, false, \
             NULL, 1, gen_random_uuid() FROM lending.application AS a \
             JOIN lending.offer AS o ON o.application_id = a.id WHERE a.id = '{}'",
            app(number)
        ));
    }

    /// The offer of a seeded application, as the decision would have left it, with a contract
    /// hash of zeros as the samples name it.
    pub(crate) fn offered(&self, number: u8, opened: &str) {
        self.in_state(number, "offered");
        let inputs = serde_json::to_string(&lending::decision::Inputs {
            policy: policy(),
            assessment: Some(assessment()),
            age: Some(30),
            level: 2,
            own_instalments: 0,
            free: 5_000_000,
            asked: 100_000,
            term: 6,
            payout: "2026-12-01".to_owned(),
            first_due_days: 30,
        })
        .unwrap();
        let id = app(number);
        self.by_the_owner(&format!(
            "INSERT INTO lending.decision VALUES ('{id}', 1, 1, '{inputs}', 3, 1, NULL, \
             'approve', 100000, 6, '[]', 'system', NULL, NULL, now(), gen_random_uuid())"
        ));
        let line = |n: u8, due: &str, left: i64| {
            format!(
                "{{\"n\":{n},\"due\":\"{due}\",\"pay\":\"{due}\",\"principal\":50000,\
                 \"interest\":1000,\"fees\":0,\"outstanding\":{left}}}"
            )
        };
        let schedule = format!(
            "[{},{}]",
            line(1, "2026-12-31", 50_000),
            line(2, "2027-01-31", 0)
        );
        self.by_the_owner(&format!(
            "INSERT INTO lending.offer VALUES ('{id}', 1, 1, 'XAF', 100000, 100000, 6, 2000, \
             268242, 'effective', 'penalty_by_day', 14, '{schedule}', '2026-12-01', 30, 'x', \
             repeat('0', 64), 'sheet-1', 'contract-1', 7, now() + interval '7 days', \
             CASE WHEN {opened} THEN now() END, NULL, false, gen_random_uuid())"
        ));
    }

    /// Puts a seeded application where earlier work would have left it.
    pub(crate) fn in_state(&self, number: u8, state: &str) {
        self.by_the_owner(&format!(
            "UPDATE lending.application SET state = '{state}', data_confirmed = true, \
             refused_at = CASE WHEN '{state}' = 'refused' THEN now() END WHERE id = '{}'",
            app(number)
        ));
    }

    /// Writes rows as they would stand after earlier work, past the guards.
    pub(crate) fn by_the_owner(&self, statement: &str) {
        let tables = [
            "application",
            "exposure",
            "allowance",
            "notice",
            "decision",
            "offer",
            "loan",
            "creation",
            "removal",
            "hardship",
            "reschedule",
            "cancellation",
            "guarantee_view",
            "guarantee",
            "bureau_record",
            "guarantee_notice",
            "sheet",
        ];
        let each = |to: &str| {
            tables
                .map(|t| format!("ALTER TABLE lending.{t} {to} TRIGGER ALL;"))
                .join(" ")
        };
        let _ = self.db.ask(&format!(
            "{} {statement}; {} \
             ALTER TABLE lending.application ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.offer ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER follow;
             ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER arrears;
             ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER signed;
             ALTER TABLE lending.accrual ENABLE ALWAYS TRIGGER post;
             ALTER TABLE lending.accrual ENABLE ALWAYS TRIGGER frozen;
             ALTER TABLE lending.allowance ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.accrual ENABLE ALWAYS TRIGGER apply;
             ALTER TABLE lending.allocation ENABLE ALWAYS TRIGGER apply;
             ALTER TABLE lending.exposure ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.guarantee ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.bureau_record ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.guarantee_view ENABLE ALWAYS TRIGGER guard;
             ALTER TABLE lending.application ENABLE ALWAYS TRIGGER end_guarantee;
             ALTER TABLE lending.offer ENABLE ALWAYS TRIGGER end_guarantee;
             ALTER TABLE lending.offer ENABLE ALWAYS TRIGGER end_guarantee_new;
             ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER guarantee;
             ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER guarantee_payout;
             ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER tell_guarantor;
             ALTER TABLE lending.reschedule ENABLE ALWAYS TRIGGER release_guarantee;",
            each("DISABLE"),
            each("ENABLE")
        ));
    }

    /// An application with every step saved, not yet submitted.
    pub(crate) fn seed(&self, number: u8, party: &str) {
        self.seed_for(number, party, "classic");
    }

    pub(crate) fn seed_of(&self, number: u8, product: &str) {
        self.seed_for(number, PERSON, product);
    }

    fn seed_for(&self, number: u8, party: &str, product: &str) {
        self.by_the_owner(&format!(
            "INSERT INTO lending.application (id, borrower, party_id, product_code, \
             product_version, currency, amount_minor, term, purpose_code, payout_target, \
             answers, document_refs, channel, language, saved_steps, state, lifetime_days, \
             expires_at, cause_id) VALUES ('{}', '{party}', '{party}', '{product}', 1, 'XAF', \
             100000, 6, 'stock', '{WALLET}', '[[\"household\",\"two\"]]', '[\"doc-1\"]', \
             'app', 'en', 7, 'started', 30, now() + interval '30 days', gen_random_uuid())",
            app(number)
        ));
    }

    /// One column of the row of an application.
    pub(crate) fn column(&self, number: u8, column: &str) -> String {
        self.db.ask(&format!(
            "SELECT {column} FROM lending.application WHERE id = '{}'",
            app(number)
        ))
    }

    pub(crate) fn count(&self, what: &str) -> usize {
        let count = self.db.ask(&format!("SELECT count(*) FROM {what}"));
        count.parse().unwrap()
    }

    /// The same database and the same other parts with another build of the module.
    pub(crate) fn with(world: &Self, module: LendingModule) -> Self {
        Self {
            keys: AtomicU32::new(5000),
            db: Arc::clone(&world.db),
            outside: world.outside.clone(),
            module,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("lending", "stf_1")
    }

    /// What the database holds: kept answers and the changes of applications.
    pub(crate) fn stored(&self) -> usize {
        let count = self.db.ask(
            "SELECT (SELECT count(*) FROM lending.request) \
             + (SELECT coalesce(sum(version), 0) FROM lending.application)",
        );
        count.parse().unwrap()
    }

    /// Everything that a call can change, in one text.
    pub(crate) fn picture(&self) -> String {
        self.db.ask(
            "SELECT (SELECT count(*) FROM lending.request)::text || '/' || \
             (SELECT coalesce(string_agg(e::text, ';' ORDER BY e.reference), '') \
              FROM lending.exposure AS e) || '/' || \
             (SELECT coalesce(string_agg(a::text, ';' ORDER BY a.id), '') \
              FROM lending.application AS a) || '/' || \
             (SELECT count(*) FROM lending.notice WHERE sent)::text || '/' || \
             (SELECT count(*) FROM lending.code_try)::text || '/' || \
             (SELECT coalesce(string_agg(b.state, ';' ORDER BY b.loan_id, b.period), '') \
              FROM lending.bureau_record AS b)",
        )
    }

    /// One call of somebody with a key of its own.
    pub(crate) async fn call_as(&self, ask: Ask, name: &str, request: Value) -> Answer {
        let key = self.keys.fetch_add(1, Ordering::SeqCst);
        self.run(keyed(ask.call().unwrap(), key), name, request)
            .await
    }

    /// One call under the key of this number: the same number is the same intention.
    pub(crate) async fn keyed(&self, key: u32, name: &str, request: Value) -> Answer {
        let ask = customer(name);
        let ask = if name == "AcceptOffer" || name == "SetAutoRepayment" {
            ask.showing(&[kit_contract::Approval::Approve])
        } else {
            ask
        };
        let call = keyed(ask.call().unwrap(), key);
        self.run(call, name, request).await
    }

    /// One call of somebody under the key of this number.
    pub(crate) async fn keyed_as(&self, key: u32, ask: Ask, name: &str, request: Value) -> Answer {
        self.run(keyed(ask.call().unwrap(), key), name, request)
            .await
    }

    async fn run(&self, call: Call, name: &str, request: Value) -> Answer {
        let outcome = dispatch(self, &call, name, Body::new(request)).await;
        match outcome {
            Ok(body) => Ok(body.into_value()),
            Err(halted) => Err(code_of(&halted)),
        }
    }

    pub(crate) async fn call(&self, name: &str, request: Value) -> Answer {
        self.call_as(customer(name), name, request).await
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

    /// A statement with a cause, as the module would make it, that has to pass.
    pub(crate) fn as_module(&self, statement: &str) {
        let role = "SET LOCAL ROLE lending_write";
        let statements = ["BEGIN", CAUSE, role, statement, "COMMIT"];
        self.db.psql("postgres", &statements).unwrap();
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
