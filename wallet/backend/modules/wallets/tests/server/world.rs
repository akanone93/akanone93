// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Wallets over a ledger, on a database of their own.

use std::sync::Arc;

use kit_contract::{Code, EntityRef, UuidText};
use kit_db::{Cause, Context, Database, DbError, Tx, Work};
use kit_ids::{
    BusinessDate, BusinessZone, ClosingTime, FixedClock, Instant, LedgerAccountId, MovementId,
    PartyId, SeededRandom,
};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{
    Chart, Intent, Ledger, LedgerEvent, LedgerPosting, LedgerSide, ModuleName, OpenAccountRequest,
};
use wallets::{
    Evidence, Fault, Line, Opened, Opening, Outbox, Place, Proposed, Settings, WalletEvent,
    WalletKind, WalletPurpose, WalletSigning, Wallets,
};

struct Silent;

impl ledger::Outbox for Silent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: LedgerEvent) -> Work<'t, (), DbError> {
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

impl World {
    pub(crate) async fn new() -> Self {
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
        let settings = Settings::new(vec![Currency::parse("ETB").unwrap()]);
        let wallets = Wallets::new(
            ledger.clone(),
            clock.clone(),
            random.clone(),
            Arc::new(settings),
            Arc::new(Silent),
        );
        let world = Self {
            db,
            database,
            ledger,
            wallets,
            clock,
            random,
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
