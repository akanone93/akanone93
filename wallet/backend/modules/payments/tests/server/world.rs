// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::testing::{Ask, PERSON};
use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, Code, Declared, Device, Hash, Principal,
    Session, Strength, UuidText,
};
use kit_db::Context;
use kit_flow::{Boundaries, StopAt};
use kit_ids::{
    ApprovalId, CellId, DeviceId, FixedClock, Instant, PartyId, SeededRandom, SessionId,
};
use kit_testdb::TestDb;
use payments::PaymentModule;

use crate::stubs::Stub;

pub(crate) type Module = PaymentModule<Stub>;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) stub: Arc<Stub>,
    pub(crate) module: Module,
    pub(crate) keys: AtomicU32,
    pub(crate) stop: Arc<StopAt>,
}

/// Names, shop texts, numbers and tokens that the tests plant: none may stand in an event.
const PLANTED: &str = "power company|water (board|company)|(gym|news|one|red|two) club|\
    blue door bakery|central bank|12345678|87654321|99991100000|11112222333344445555|\
    5550-1111-2222-3333-4444";

/// Every event that any test made the module write is searched when its world ends.
impl Drop for World {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let found = self.db.ask(&format!(
            "SELECT coalesce(string_agg(DISTINCT kind, ' '), '') FROM payment.kit_outbox \
             WHERE lower(subject || ' ' || data::text) ~ '{PLANTED}'"
        ));
        assert_eq!(found, "", "events with a planted word");
    }
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(payments::MIGRATIONS).await;
        let stub = Arc::new(Stub::new());
        let now = Instant::from_unix_millis(1_796_115_600_000).unwrap();
        let stop = Arc::new(StopAt::default());
        let module = PaymentModule::new(
            Arc::new(FixedClock::new(now)),
            Arc::new(SeededRandom::new(7)),
            stub.clone(),
            &[7; 32],
            &[9; 32],
        )
        .watched_by(Boundaries::watched(stop.clone()));
        Self {
            db,
            stub,
            module,
            keys: AtomicU32::new(1),
            stop,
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

    /// A call of the customer with an approval of this number and act.
    #[expect(
        clippy::disallowed_methods,
        reason = "a test stands in for the program that checks the signatures"
    )]
    pub(crate) fn approved<O: Declared>(&self, approval: u32, act: &str) -> Admitted<O> {
        let approval = format!("apr_01jv000000e0080000000{approval:05}");
        let approval = ApprovalId::parse(&approval).unwrap();
        let act = Code::parse(act).unwrap();
        let digest = Hash::parse(&"0".repeat(64)).unwrap();
        let approved = Approved::proven(approval, Strength::Approve, act, digest);
        self.person(Channel::App, Some(approved))
    }

    /// The same with the stronger approval.
    #[expect(
        clippy::disallowed_methods,
        reason = "a test stands in for the program that checks the signatures"
    )]
    pub(crate) fn approved_plus<O: Declared>(&self, approval: u32, act: &str) -> Admitted<O> {
        let approval = format!("apr_01jv000000e0080000000{approval:05}");
        let approval = ApprovalId::parse(&approval).unwrap();
        let act = Code::parse(act).unwrap();
        let digest = Hash::parse(&"0".repeat(64)).unwrap();
        let approved = Approved::proven(approval, Strength::ApprovePlus, act, digest);
        self.person(Channel::App, Some(approved))
    }

    /// A call of the customer over this channel.
    #[expect(
        clippy::disallowed_methods,
        reason = "a test stands in for the program that checks the signatures"
    )]
    pub(crate) fn person<O: Declared>(
        &self,
        channel: Channel,
        approved: Option<Approved>,
    ) -> Admitted<O> {
        let party = PartyId::parse(PERSON).unwrap();
        let digest = Hash::parse(&"0".repeat(64)).unwrap();
        let id = SessionId::parse("ses_01jv000000e00800000000000e").unwrap();
        let session = Session::proven(id, party, digest);
        let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
        let principal = Principal::person(cell, channel, Caller::Customer, session, approved);
        let device = Device {
            id: DeviceId::parse("dev_01jv000000e00800000000000d").unwrap(),
            assurance: Assurance::Al3,
        };
        let principal = principal.unwrap().on_device(device);
        let deadline = Instant::from_unix_millis(4_102_444_800_000).unwrap();
        let shown = Call::new(principal, deadline)
            .with_key(self.key())
            .with_features([O::OPERATION.feature]);
        Admitted::check(&shown).unwrap()
    }

    /// The same, of another person.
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
