// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Wallets over a ledger, on a database of their own.

use std::sync::{Arc, Mutex};

use kit_contract::{Code, EntityRef, UuidText};
use kit_db::{Cause, Context, Database, DbError, Tx, Work};
use kit_flow::{Boundaries, StopAt};
use kit_ids::{
    BusinessDate, BusinessZone, Clock as _, ClosingTime, FixedClock, Instant, LedgerAccountId,
    MovementId, PartyId, SeededRandom, SystemClock,
};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{
    Chart, Intent, Ledger, LedgerEvent, LedgerPosting, LedgerSide, ModuleName, OpenAccountRequest,
};
use wallets::{
    About, CellLevel, Evidence, Fault, Line, Opened, Opening, Outbox, Place, Proposed, Settings,
    Stops, WalletEvent, WalletKind, WalletPurpose, WalletSigning, Wallets,
};

struct Silent;

impl ledger::Outbox for Silent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: LedgerEvent) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

/// The events that the wallets have written, and what is stopped.
#[derive(Default)]
pub(crate) struct Heard(pub(crate) Mutex<Vec<(String, WalletEvent)>>);

/// What a test has stopped.
#[derive(Clone, Default)]
pub(crate) enum Order {
    #[default]
    Nothing,
    NoAnswer,
    Covers(About),
}

#[derive(Default)]
pub(crate) struct Orders(Mutex<Order>);

impl Orders {
    /// No answer at all.
    pub(crate) fn silent(&self) {
        *self.0.lock().unwrap() = Order::NoAnswer;
    }

    /// Stops what has this party, this wallet or this class.
    pub(crate) fn stop(&self, about: About) {
        *self.0.lock().unwrap() = Order::Covers(about);
    }
}

impl Stops for Orders {
    fn holds<'t>(&'t self, _: &'t mut Tx<'_>, about: &'t About) -> Work<'t, Option<bool>, DbError> {
        let order = self.0.lock().unwrap().clone();
        let answer = match order {
            Order::Nothing => Some(false),
            Order::NoAnswer => None,
            Order::Covers(stop) => Some(
                stop.party.is_some() && stop.party == about.party
                    || stop.wallet.is_some() && stop.wallet == about.wallet
                    || stop.class.is_some() && stop.class == about.class,
            ),
        };
        Box::pin(async move { Ok(answer) })
    }
}

impl Outbox for Heard {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        subject: String,
        event: WalletEvent,
    ) -> Work<'t, (), DbError> {
        self.0.lock().unwrap().push((subject, event));
        Box::pin(async { Ok(()) })
    }
}

impl Outbox for Silent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: String, _: WalletEvent) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) database: Database,
    pub(crate) ledger: Ledger,
    pub(crate) wallets: Wallets,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: Arc<SeededRandom>,
    pub(crate) heard: Arc<Heard>,
    pub(crate) orders: Arc<Orders>,
    pub(crate) stop: Arc<StopAt>,
}

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn money(units: i64) -> Money {
    Money::new(Currency::parse("ETB").unwrap(), units)
}

pub(crate) fn intent(key: &str) -> Intent {
    Intent {
        module: ModuleName::parse("movement").unwrap(),
        key: code(key),
    }
}

pub(crate) fn key(nth: u32) -> UuidText {
    UuidText::parse(&format!("0192f0c1-0000-4000-8000-{nth:012}")).unwrap()
}

/// A moment after the day of the test: the database looks at its own clock too.
pub(crate) fn later() -> Instant {
    let month = 30 * 24 * 3_600_000;
    Instant::from_unix_millis(SystemClock.now().unix_millis() + month).unwrap()
}

impl World {
    pub(crate) async fn new() -> Self {
        Self::with(Settings::new(vec![Currency::parse("ETB").unwrap()])).await
    }

    pub(crate) async fn with(settings: Settings) -> Self {
        let migrations = [ledger::MIGRATIONS, wallets::MIGRATIONS].concat();
        let db = TestDb::new(&migrations).await;
        let database = db.open("engine", kit_testdb::LIMITS);
        let start = Instant::parse("2026-03-10T09:00:00.000Z").unwrap();
        let clock = Arc::new(FixedClock::new(start));
        let random = Arc::new(SeededRandom::new(11));
        let zone = BusinessZone::parse("Africa/Addis_Ababa").unwrap();
        let closing = ClosingTime::parse("00:00").unwrap();
        let ledger = Ledger::new(
            clock.clone(),
            random.clone(),
            Arc::new(Arc::new(ledger::Settings::new(
                Chart::standard(),
                zone,
                closing,
            ))),
            Arc::new(Silent),
        );
        let heard = Arc::new(Heard::default());
        let orders = Arc::new(Orders::default());
        let stop = Arc::new(StopAt::default());
        let wallets = Wallets::new(
            ledger.clone(),
            clock.clone(),
            random.clone(),
            Arc::new(settings),
            heard.clone(),
            orders.clone(),
        )
        .with_levels(Arc::new(CellLevel::Normal))
        .watched_by(Boundaries::watched(stop.clone()));
        let world = Self {
            db,
            database,
            ledger,
            wallets,
            clock,
            random,
            heard,
            orders,
            stop,
        };
        let day = BusinessDate::parse("2026-03-10").unwrap();
        while world
            .context()
            .transaction(Cause::operation("ledger.TurnDay"), async |tx| {
                world.ledger.turn_day(tx, day).await
            })
            .await
            .unwrap()
            .is_some()
        {}
        world
    }

    /// The same database with wallets of other settings.
    pub(crate) fn configure(&mut self, settings: Settings) {
        self.wallets = Wallets::new(
            self.ledger.clone(),
            self.clock.clone(),
            self.random.clone(),
            Arc::new(settings),
            self.heard.clone(),
            self.orders.clone(),
        )
        .with_levels(Arc::new(CellLevel::Normal));
    }

    /// Moves the ledger to `next` and closes every day before it.
    pub(crate) async fn close_before(&self, next: &str) {
        let day = BusinessDate::parse(next).unwrap();
        while self
            .context()
            .transaction(Cause::operation("ledger.TurnDay"), async |tx| {
                self.ledger.turn_day(tx, day).await
            })
            .await
            .unwrap()
            .is_some()
        {}
        let mut context = self.context();
        let left = self
            .ledger
            .close_days(&mut context, core::time::Duration::ZERO)
            .await
            .unwrap();
        assert!(left.is_empty(), "{left:?}");
    }

    /// An account of the ledger that is no wallet.
    pub(crate) async fn account(&self, code_of: &str, owner: Option<&str>) -> LedgerAccountId {
        let request = OpenAccountRequest {
            code: code(code_of),
            currency: Currency::parse("ETB").unwrap(),
            owner_ref: owner.map(|id| EntityRef::parse(id).unwrap()),
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        self.context()
            .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                self.ledger.open_account(tx, &request).await
            })
            .await
            .unwrap()
            .account
            .id
    }

    /// The outcome of one statement run as the role of the module, with a cause.
    pub(crate) fn as_module(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'wallet.Test', \
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE wallet_write";
        self.db
            .psql("engine", &["BEGIN", cause, role, statement, "COMMIT"])
    }

    pub(crate) fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    /// One change in a transaction of its own, completed also after a refusal of the module:
    /// a refusal leaves nothing behind.
    pub(crate) async fn run<T>(
        &self,
        mut work: impl AsyncFnMut(&Wallets, &mut Tx<'_>) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        self.context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                work(&self.wallets, tx).await
            })
            .await
    }

    pub(crate) fn party(&self) -> PartyId {
        PartyId::new(&*self.clock, &*self.random)
    }

    pub(crate) fn movement(&self) -> MovementId {
        MovementId::new(&*self.clock, &*self.random)
    }

    /// The main wallet of a person, confirmed by this person.
    #[expect(clippy::unused_self, reason = "reads as the other makers of openings")]
    pub(crate) fn main(&self, nth: u32, party: PartyId) -> Opening {
        Opening {
            key: key(nth),
            kind: WalletKind::Customer,
            purpose: WalletPurpose::Main,
            currency: Currency::parse("ETB").unwrap(),
            owner: EntityRef::parse(&party.to_string()).unwrap(),
            signing: None,
            holders: Vec::new(),
            evidence: Evidence {
                class: code("confirmation"),
                hash: [7; 32],
                confirmed_by: Some(party),
            },
        }
    }

    pub(crate) fn joint(
        &self,
        nth: u32,
        owner: PartyId,
        other: Proposed,
        signing: WalletSigning,
    ) -> Opening {
        Opening {
            purpose: WalletPurpose::Joint,
            signing: Some(signing),
            holders: vec![other],
            ..self.main(nth, owner)
        }
    }

    pub(crate) async fn open(&self, opening: &Opening) -> Result<Opened, Fault> {
        self.run(async |wallets, tx| wallets.open(tx, opening).await)
            .await
    }

    pub(crate) async fn bank(&self) -> LedgerAccountId {
        let request = OpenAccountRequest {
            code: code("1000"),
            currency: Currency::parse("ETB").unwrap(),
            owner_ref: None,
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        self.context()
            .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                self.ledger.open_account(tx, &request).await
            })
            .await
            .unwrap()
            .account
            .id
    }

    pub(crate) fn posting(&self) -> LedgerPosting {
        LedgerPosting {
            source_key: code("unused"),
            movement_id: self.movement(),
            rule: code("transfer:1"),
            kind: code("transfer"),
            reverses: None,
            business_date: None,
            value_date: None,
            lines: Vec::new(),
            captures: Vec::new(),
        }
    }

    pub(crate) async fn pay(
        &self,
        name: &str,
        from: Place,
        to: Place,
        units: i64,
        approved: &[PartyId],
    ) -> Result<(), Fault> {
        let lines = lines(from, to, units);
        let posting = self.posting();
        let intent = intent(name);
        self.run(async |wallets, tx| {
            wallets
                .post(tx, &intent, posting.clone(), &lines, approved)
                .await
        })
        .await
        .map(|_| ())
    }

    pub(crate) async fn available(&self, wallet: kit_ids::WalletId) -> i64 {
        self.run(async |wallets, tx| wallets.balance(tx, wallet).await)
            .await
            .unwrap()
            .available
            .minor_units()
    }
}

pub(crate) fn lines(from: Place, to: Place, units: i64) -> [Line; 2] {
    let line = |place, side| Line {
        place,
        side,
        amount: money(units),
    };
    [line(from, LedgerSide::Debit), line(to, LedgerSide::Credit)]
}
