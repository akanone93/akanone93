// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, UuidText};
use kit_db::Context;
use kit_ids::{FixedClock, Instant, SeededRandom};
use kit_testdb::TestDb;
use payments::PaymentModule;

use crate::stubs::Stub;

pub(crate) type Module = PaymentModule<Stub>;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) stub: Arc<Stub>,
    pub(crate) module: Module,
    keys: AtomicU32,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(payments::MIGRATIONS).await;
        let stub = Arc::new(Stub::new());
        let now = Instant::from_unix_millis(1_796_115_600_000).unwrap();
        let module = PaymentModule::new(
            Arc::new(FixedClock::new(now)),
            Arc::new(SeededRandom::new(7)),
            stub.clone(),
            &[7; 32],
        );
        Self {
            db,
            stub,
            module,
            keys: AtomicU32::new(1),
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("payments", "stf_1")
    }

    /// A new idempotency key.
    pub(crate) fn key(&self) -> UuidText {
        let n = self.keys.fetch_add(1, Ordering::Relaxed);
        UuidText::parse(&format!("00000000-0000-4000-8000-{n:012x}")).unwrap()
    }

    /// A call of this kind of caller with a key of its own.
    pub(crate) fn call<O: Declared>(&self, caller: Caller) -> Admitted<O> {
        Self::keyed(caller, self.key(), false)
    }

    /// The same, of another person.
    #[expect(dead_code, reason = "used by the next part")]
    pub(crate) fn other<O: Declared>(&self) -> Admitted<O> {
        Self::keyed(Caller::Customer, self.key(), true)
    }

    /// A call with a given key, to repeat a request.
    pub(crate) fn keyed<O: Declared>(caller: Caller, key: UuidText, another: bool) -> Admitted<O> {
        let ask = Ask::new(O::OPERATION, caller).unwrap();
        let ask = if another { ask.another() } else { ask };
        Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
    }

    /// A statement of the module's own role, written by hand; the refusal of the database.
    pub(crate) fn by_hand(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'payment.ByHand', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE payment_write";
        self.db
            .psql("payments", &["BEGIN", cause, role, statement, "COMMIT"])
    }

    /// Changes rows as the administrator, past the triggers, to move time.
    pub(crate) fn age(&self, table: &str, statement: &str) {
        let off = format!("ALTER TABLE {table} DISABLE TRIGGER USER");
        let on = format!("ALTER TABLE {table} ENABLE TRIGGER USER");
        self.db
            .psql("postgres", &[&off, statement, &on])
            .expect("the rows are changed");
    }
}
