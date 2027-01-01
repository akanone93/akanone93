// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, with the module over it and
//! the company that a test starts from.

use std::sync::Arc;

use business::{BusinessModule, OPERATIONS, Settings};
use kit_contract::testing::{Ask, COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{Body, Caller, Halted, Operation, UuidText};
use kit_db::Context;
use kit_ids::{FixedClock, Instant, SeededRandom};
use kit_testdb::TestDb;
use serde_json::Value;

use crate::billing_world::{Ledger, keys};
use crate::others::StandIn;

pub(crate) const NOW: &str = "2026-12-01T09:15:04.120Z";

pub(crate) fn id(prefix: &str, end: &str) -> String {
    format!("{prefix}_01jv000000e00800000000000{end}")
}

pub(crate) fn uuid(end: u8) -> String {
    format!("01923f8e-7c1a-7000-8000-00000000000{end}")
}

/// The rights of an owner: everything that §10.2 names, on every account.
pub(crate) const ALL_RIGHTS: &str = r#"[
{"service":"BUSINESS_RIGHT_SERVICE_PAYMENTS","actions":["BUSINESS_ACTION_VIEW",
 "BUSINESS_ACTION_CREATE","BUSINESS_ACTION_APPROVE"],"allAccounts":true},
{"service":"BUSINESS_RIGHT_SERVICE_SUPPLIERS","actions":["BUSINESS_ACTION_VIEW",
 "BUSINESS_ACTION_CREATE","BUSINESS_ACTION_APPROVE"],"allAccounts":true},
{"service":"BUSINESS_RIGHT_SERVICE_INVOICES","actions":["BUSINESS_ACTION_VIEW",
 "BUSINESS_ACTION_CREATE"],"allAccounts":true},
{"service":"BUSINESS_RIGHT_SERVICE_COLLECTIONS","actions":["BUSINESS_ACTION_VIEW",
 "BUSINESS_ACTION_CREATE"],"allAccounts":true},
{"service":"BUSINESS_RIGHT_SERVICE_STATEMENTS","actions":["BUSINESS_ACTION_VIEW",
 "BUSINESS_ACTION_EXPORT"],"allAccounts":true},
{"service":"BUSINESS_RIGHT_SERVICE_POSITION","actions":["BUSINESS_ACTION_VIEW"],
 "allAccounts":true}]"#;

#[derive(Clone)]
pub(crate) struct World {
    pub(crate) db: Arc<TestDb>,
    #[expect(dead_code, reason = "works when the last copy of the world ends")]
    pub(crate) look: Arc<Look>,
    pub(crate) others: Arc<StandIn>,
    pub(crate) billing: Arc<Ledger>,
    pub(crate) module: BusinessModule,
}

/// Every test ends with this look at its events: those that ask nobody for anything name who is
/// told, and never somebody outside the company.
pub(crate) struct Look(Arc<TestDb>);

impl Drop for Look {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let strange = self.0.ask(
            "SELECT coalesce(string_agg(o.kind || ' ' || o.data, ';'), '')
             FROM business.kit_outbox AS o
             WHERE split_part(o.kind, '.', 2) IN ('changeRequested', 'changeApplied',
                 'accountClosed', 'supplierChanged', 'positionWarning', 'orderDecided',
                 'bulkChecked', 'bulkFinished', 'invoicePaid')
             AND (coalesce(jsonb_array_length(o.data::jsonb->'partyIds'), 0) = 0 OR EXISTS (
                 SELECT FROM jsonb_array_elements_text(o.data::jsonb->'partyIds') AS t (party)
                 WHERE NOT EXISTS (SELECT FROM business.member AS m
                     WHERE m.account_id = o.subject AND m.party_id = t.party)))",
        );
        assert_eq!(strange, "", "an event tells nobody or a stranger");
    }
}

impl World {
    /// Nothing but the schema.
    pub(crate) async fn empty() -> Self {
        let db = Arc::new(TestDb::new(business::MIGRATIONS).await);
        let others = Arc::new(StandIn::default());
        let clock = Arc::new(FixedClock::new(Instant::parse(NOW).unwrap()));
        let random = Arc::new(SeededRandom::new(7));
        let billing = Arc::new(Ledger::default());
        let module = BusinessModule::new(clock, random, Settings::default(), others.clone())
            .unwrap()
            .with_billing(billing.clone(), Arc::new(keys()));
        let look = Arc::new(Look(db.clone()));
        Self {
            db,
            look,
            others,
            billing,
            module,
        }
    }

    /// Writes rows past the rules, as the administrator: only a test starts in the middle. One
    /// call for all of them, as each call starts a program.
    pub(crate) fn seed(&self, statements: &str) {
        let tables = [
            "business.account",
            "business.member",
            "business.change",
            "business.orders",
            "business.supplier",
            "business.option",
            "business.vote",
            "business.substitution",
            "business.substitution_end",
            "business.invoice",
            "business.series",
            "business.collection",
            "business.line",
            "business.reference",
            "business.payment",
            "business.export",
            "business.delivery",
            "business.delivery_run",
            "business.floor",
            "business.file_line",
            "business.file",
            "business.mandate",
            "business.mandate_upload",
            "business.debit",
            "business.audit",
            "business.rule_set",
            "business.technical_user",
        ];
        let off = tables.map(|t| format!("ALTER TABLE {t} DISABLE TRIGGER USER;"));
        let on = tables.map(|t| format!("ALTER TABLE {t} ENABLE TRIGGER USER;"));
        let _ = self
            .db
            .ask(&format!("{} {statements} {}", off.join(" "), on.join(" ")));
    }

    pub(crate) fn context(&self) -> Context {
        self.db.context("business", "stf_1")
    }

    /// A statement written as the role of the module, with a cause, as a taken-over module could.
    pub(crate) fn as_module(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'business.AddUser', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE business_write";
        let all = ["BEGIN", cause, role, statement, "COMMIT"];
        self.db.psql("postgres", &all)
    }

    /// A company with the signed-in person and a second administrator, `OTHER_PERSON`.
    pub(crate) async fn pair() -> Self {
        let world = Self::empty().await;
        world.seed(
            &(company("a", COMPANY, "team", &[PERSON])
                + &member("a", OTHER_PERSON, "active", true)),
        );
        world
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

    pub(crate) fn state_of(&self, end: &str, party: &str) -> String {
        let account = id("biz", end);
        self.one(&format!(
            "SELECT state FROM business.member WHERE account_id = '{account}'
             AND party_id = '{party}'"
        ))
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
        let call = ask.call().unwrap().with_key(key);
        match self.call(&call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    /// The same as the signed-in person, or as the second person, with the lightest approval.
    pub(crate) async fn does(&self, name: &str, key: u32, request: Value) -> Result<Value, String> {
        self.ask(&caller(name), name, key, request).await
    }
}

pub(crate) fn team() -> String {
    let mut rows = company("a", COMPANY, "team", &[PERSON]);
    for end in ["k", "h"] {
        rows.push_str(&member("a", &id("pty", end), "active", true));
    }
    rows
}

/// An account with its owners as active administrators.
pub(crate) fn company(end: &str, organisation: &str, mode: &str, owners: &[&str]) -> String {
    let (account, application) = (id("biz", end), id("app", end));
    let wallet = id("wal", end);
    let list = owners.join(",");
    let mut rows = format!(
        "INSERT INTO business.account (id, party_id, application_id, mode, state,
            wallet_ids, owner_ids, changed_by, cause_id)
         VALUES ('{account}', '{organisation}', '{application}', '{mode}', 'active',
            '{{{wallet}}}', '{{{list}}}', 'system', gen_random_uuid());"
    );
    for owner in owners {
        rows.push_str(&member(end, owner, "active", true));
    }
    rows
}

pub(crate) fn member(end: &str, party: &str, state: &str, administer: bool) -> String {
    let account = id("biz", end);
    let until = if state == "invited" {
        "transaction_timestamp() + interval '7 days'"
    } else {
        "NULL"
    };
    let rights = ALL_RIGHTS.replace('\n', "");
    format!(
        "INSERT INTO business.member (account_id, party_id, state, rights, administer,
            external, invited_until, changed_by, cause_id)
         VALUES ('{account}', '{party}', '{state}', '{rights}', {administer}, false,
            {until}, 'system', gen_random_uuid());"
    )
}

/// A change of company `a` that waits, with the hash that the samples name.
pub(crate) fn waiting(number: u8, proposer: &str, item: &str) -> String {
    let (change, account, hash) = (uuid(number), id("biz", "a"), "ab".repeat(32));
    format!(
        "INSERT INTO business.change (id, account_id, kind, item, payload, content_hash,
            proposer, state, cause_id)
         VALUES ('{change}', '{account}', 'user_add', '{item}',
            '{{\"rights\":[],\"administer\":false,\"external\":false,\
               \"invite_seconds\":604800}}', '{hash}', '{proposer}', 'waiting',
            gen_random_uuid());"
    )
}

pub(crate) fn operation(name: &str) -> &'static Operation {
    OPERATIONS.iter().find(|o| o.name == name).unwrap()
}

/// The first caller of the operation, with what the declaration asks for.
pub(crate) fn caller(name: &str) -> Ask {
    let operation = operation(name);
    Ask::by(operation, operation.access.first().unwrap())
}

pub(crate) fn of_kind(name: &str, kind: Caller) -> Ask {
    Ask::new(operation(name), kind).unwrap()
}

/// An order of company `a` over 1,000 units that waits, with the hash that the samples name.
pub(crate) fn order(number: u8, creator: &str, state: &str, requirement: &str) -> String {
    let (order, account, wallet) = (uuid(number), id("biz", "a"), id("wal", "a"));
    let (hash, content) = ("ab".repeat(32), id("mov", &number.to_string()));
    format!(
        "INSERT INTO business.orders (id, account_id, creator_id, kind, service, content_id,
            wallet_id, amount_minor, currency, new_supplier, content_hash, requirement, state,
            urgent, expires_at, cause_id)
         VALUES ('{order}', '{account}', '{creator}', 'payment', 'payments', '{content}',
            '{wallet}', 1000, 'XAF', false, '{hash}', '{requirement}', '{state}', false,
            transaction_timestamp() + interval '1 day', gen_random_uuid());"
    )
}

pub(crate) const TWO: &str = r#"{"total":2,"groupA":0,"groupB":0,"fixedOrder":false}"#;

/// A supplier of company `a` with the saved account `end`.
pub(crate) fn supplier(number: u8, end: &str, proposer: &str, state: &str) -> String {
    let (supplier, account, external) = (uuid(number), id("biz", "a"), id("xac", end));
    let hash = number.to_string().repeat(64);
    let (confirmed, usable) = match state {
        "proposed" => ("NULL".to_owned(), "NULL"),
        "waiting_period" => (
            format!("'{}'", id("pty", "h")),
            "transaction_timestamp() + interval '1 day'",
        ),
        _ => (format!("'{}'", id("pty", "h")), "transaction_timestamp()"),
    };
    format!(
        "INSERT INTO business.supplier (id, account_id, external_ref, masked, details_hash,
            name_check, proposed_by, confirmed_by, usable_from, state, cause_id)
         VALUES ('{supplier}', '{account}', '{external}', '****1234', '{hash}', 'match',
            '{proposer}', {confirmed}, {usable}, '{state}', gen_random_uuid());"
    )
}
