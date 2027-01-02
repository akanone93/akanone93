// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use std::sync::{Arc, Mutex};

use kit_contract::testing::Ask;
use kit_contract::{
    ActingFor, Approval, Body, Call, Caller, Code, Door, EntityRef, Evidence, Halted, Operation,
    UuidText,
};
use kit_db::Context;
use kit_ids::{FixedClock, SeededRandom};
use kit_testdb::TestDb;
use merchants::MerchantModule;
use serde_json::{Value, json};

use crate::outside::Fake;
use crate::seed::{self, KEY, SHOP};

pub(crate) type Done = Result<Value, String>;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) outside: Fake,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) module: MerchantModule<Fake>,
    /// Statements of a situation that wait for each other.
    ready: Mutex<Vec<String>>,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(merchants::MIGRATIONS).await;
        let outside = Fake::default();
        let clock = Arc::new(FixedClock::new(seed::now()));
        let random = Arc::new(SeededRandom::new(7));
        let module = MerchantModule::new(outside.clone(), Arc::<FixedClock>::clone(&clock), random);
        let world = Self {
            db,
            outside,
            clock,
            module,
            ready: Mutex::default(),
        };
        let taken = world.module.take_paper_rules(&mut world.context()).await;
        taken.unwrap();
        world
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("merchants", "stf_1")
    }

    /// Rows that a second effect of a repeat would add to.
    pub(crate) fn effects(&self) -> usize {
        let count = self.db.ask(
            "SELECT (SELECT count(*) FROM merchants.request) \
             + (SELECT count(*) FROM merchants.refund)",
        );
        count.parse().unwrap()
    }

    /// The call of the server of the shop, as the edge builds it.
    pub(crate) fn for_shop(call: &Call) -> Call {
        let right = Code::parse(&format!("key:{KEY}")).unwrap();
        // Another caller of the suite is another shop.
        let other = call.principal().party().is_some();
        let shop = if other {
            SHOP.replace("00s", "00z")
        } else {
            SHOP.to_owned()
        };
        let shop = ActingFor::proven(EntityRef::parse(&shop).unwrap(), [right]);
        let mut built = Call::new(call.principal().clone().acting(shop), call.deadline());
        if let Some(key) = call.key() {
            built = built.with_key(key.clone());
        }
        built
    }

    pub(crate) async fn send(&self, call: &Call, name: &str, request: Value) -> Done {
        match self.call(call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    /// The caller of this kind with the approval that the operation needs.
    pub(crate) fn ask(name: &str, caller: Caller) -> Ask {
        let operation = Operation::find(merchants::OPERATIONS, name).unwrap();
        let access = operation
            .access
            .iter()
            .find(|a| a.caller == caller)
            .unwrap();
        Ask::by(operation, access)
    }

    pub(crate) fn key(number: u32) -> UuidText {
        UuidText::parse(&format!("00000000-0000-4000-8000-{number:012}")).unwrap()
    }

    /// The owner, or another person, at the portal of merchants.
    pub(crate) async fn does(&self, who: &str, name: &str, key: u32, request: Value) -> Done {
        let call = Self::ask(name, Caller::Merchant).call().unwrap();
        let call = if who == seed::ME {
            call
        } else {
            signed_in(&call, who)
        };
        self.send(&call.with_key(Self::key(key)), name, request)
            .await
    }

    /// A person in the own app.
    pub(crate) async fn customer(&self, who: &str, name: &str, request: Value) -> Done {
        let call = Self::ask(name, Caller::Customer).call().unwrap();
        self.send(&signed_in(&call, who), name, request).await
    }

    /// The owner, acting for somebody or for nobody.
    pub(crate) async fn acting(&self, name: &str, whom: Option<&str>, request: Value) -> Done {
        let caller = match whom {
            Some(_) => Caller::Merchant,
            None => Caller::Customer,
        };
        let call = Self::ask(name, caller).call().unwrap();
        let old = call.principal();
        let Evidence::Session(session) = old.evidence() else {
            unreachable!("a read needs a session only");
        };
        let mut new = kit_contract::Principal::person(
            old.cell(),
            old.channel(),
            old.caller(),
            session.clone(),
            None,
        )
        .unwrap();
        if let Some(whom) = whom {
            let whom = EntityRef::parse(whom).unwrap();
            new = new.acting(ActingFor::proven(whom, [Code::parse("shop.user").unwrap()]));
        }
        if let Some(device) = old.device() {
            new = new.on_device(device);
        }
        self.send(&Call::new(new, call.deadline()), name, request)
            .await
    }

    /// Two persons of the staff with a reason.
    pub(crate) async fn staff(&self, name: &str, key: u32, request: Value) -> Done {
        let ask = Self::ask(name, Caller::Staff);
        let heavy = [Approval::FourEyes, Approval::Reason];
        let reading = !Operation::find(merchants::OPERATIONS, name)
            .unwrap()
            .changes();
        let ask = if reading { ask } else { ask.showing(&heavy) };
        self.send(&ask.call().unwrap().with_key(Self::key(key)), name, request)
            .await
    }

    /// The first kind of caller of the operation.
    pub(crate) async fn first(&self, name: &str, key: u32, request: Value) -> Done {
        let operation = Operation::find(merchants::OPERATIONS, name).unwrap();
        let call = Ask::by(operation, &operation.access[0]).call().unwrap();
        self.send(&call.with_key(Self::key(key)), name, request)
            .await
    }

    /// The server of the online shop.
    pub(crate) async fn server(&self, name: &str, key: u32, request: Value) -> Done {
        let call = Self::ask(name, Caller::Partner).call().unwrap();
        self.send(&call.with_key(Self::key(key)), name, request)
            .await
    }

    /// Runs statements as the administrator, with a cause.
    pub(crate) fn by_hand(&self, statements: &[String]) {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'merchant.Seed', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let mut all = vec!["BEGIN", cause];
        all.extend(statements.iter().map(String::as_str));
        all.push("COMMIT");
        self.db.psql("postgres", &all).unwrap();
    }

    /// One change by its function, with IDs that the test knows. It stands ready until `settle`.
    pub(crate) fn change(&self, name: &str, who: &Value, request: &Value, given: &Value) {
        // The state that the request has read is the present one.
        let etag = "jsonb_build_object('etag', (SELECT etag FROM merchants.merchant \
                    ORDER BY row_id LIMIT 1))";
        self.ready.lock().unwrap().push(format!(
            "SELECT merchants.change('{name}', '{who}', '{request}'::jsonb || {etag}, '{given}')"
        ));
    }

    /// Does everything that stands ready, in one transaction.
    pub(crate) fn settle(&self) {
        let ready = core::mem::take(&mut *self.ready.lock().unwrap());
        if !ready.is_empty() {
            self.by_hand(&ready);
        }
    }

    /// The module itself, at the time of the tests.
    pub(crate) fn itself() -> Value {
        json!({"at": seed::now().to_string(), "staff": []})
    }

    /// Gives a row an ID that the test knows.
    pub(crate) fn named(&self, table: &str, id: &str) {
        let last = format!("(SELECT max(row_id) FROM merchants.{table})");
        self.ready.lock().unwrap().extend([
            "SET LOCAL session_replication_role = replica".to_owned(),
            format!("UPDATE merchants.{table} SET id = '{id}' WHERE row_id = {last}"),
            "SET LOCAL session_replication_role = origin".to_owned(),
        ]);
    }
}

/// The same call by somebody else.
pub(crate) fn signed_in(call: &Call, who: &str) -> Call {
    use kit_contract::{Principal, Session};
    use kit_ids::{PartyId, SessionId};
    let old = call.principal();
    let shown = match old.evidence() {
        Evidence::Approval(session, approved) => (session, Some(approved.clone())),
        Evidence::Session(session) => (session, None),
        _ => unreachable!("a person has a session"),
    };
    let id = SessionId::parse(&who.replace("pty_", "ses_")).unwrap();
    let session = Session::proven(
        id,
        PartyId::parse(who).unwrap(),
        shown.0.phone_key().clone(),
    );
    let mut new =
        Principal::person(old.cell(), old.channel(), old.caller(), session, shown.1).unwrap();
    if let Some(acting) = old.acting_for() {
        new = new.acting(acting.clone());
    }
    if let Some(device) = old.device() {
        new = new.on_device(device);
    }
    Call::new(new, call.deadline())
}
