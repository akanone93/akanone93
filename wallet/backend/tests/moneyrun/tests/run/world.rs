// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine as `parts/engine/src/compose.rs` puts it together, on a database of the run.
//! Risk and people are doubles: `compose` itself asks a concrete client of `parties`, which a
//! test cannot stand in for.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::{Code, EntityRef};
use kit_db::{Cause, Context, Database};
use kit_ids::{
    BusinessDate, BusinessZone, CellId, Clock, ClosingTime, DeviceId, FixedClock, Instant,
    LedgerAccountId, MovementId, PartyId, SeededRandom, SessionId, WalletId,
};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{Chart, Ledger, LedgerPosting, LedgerSide, ModuleName};
use movement::{Engine, Parts, WalletFacts};
use pricing_limits as pricing;
use wallets::{Evidence, Line, NativeProvider, Opening, Place, Wallets};

pub(crate) use crate::outside::{Outside, Silent, rules};

pub(crate) const CELL: &str = "cel_01jv000000e00800000000000c";
pub(crate) const START: &str = "2026-03-10T09:00:00.000Z";
/// Three hours: the business zone of the ledger and of the limits.
pub(crate) const OFFSET_MS: i64 = 10_800_000;

pub(crate) fn pcode(text: &str) -> pricing::Code {
    pricing::Code::parse(text).unwrap()
}

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn etb() -> Currency {
    Currency::parse("ETB").unwrap()
}

pub(crate) fn money(units: i64) -> Money {
    Money::new(etb(), units)
}

/// A UUID of version 4 form, for keys and IDs that the test chooses.
pub(crate) fn uuid(nth: u32) -> kit_contract::UuidText {
    kit_contract::UuidText::parse(&format!("0192f0c1-0000-4000-8000-{nth:012}")).unwrap()
}

#[derive(Clone)]
pub(crate) struct Person {
    pub(crate) party: PartyId,
    pub(crate) session: SessionId,
    pub(crate) device: DeviceId,
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) database: Database,
    pub(crate) wallets: Wallets,
    pub(crate) ledger: Ledger,
    pub(crate) parts: Parts,
    pub(crate) engine: Engine,
    pub(crate) outside: Arc<Outside>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: Arc<SeededRandom>,
    pub(crate) persons: Vec<Person>,
    /// The wallets, and the person who owns each.
    pub(crate) purse: Vec<(WalletId, usize)>,
    pub(crate) bank: LedgerAccountId,
    nth: AtomicU32,
}

impl World {
    /// `persons` with one wallet each; the first `second` of them have a second one.
    pub(crate) async fn new(seed: u64, persons: usize, second: usize, daily: i64) -> Self {
        let migrations = [
            ledger::MIGRATIONS,
            pricing::MIGRATIONS,
            wallets::MIGRATIONS,
            movement::MIGRATIONS,
        ]
        .concat();
        let db = TestDb::new(&migrations).await;
        let limits = kit_db::Limits {
            connections: 40,
            ..kit_testdb::LIMITS
        };
        let database = db.open("engine", limits);
        let clock = Arc::new(FixedClock::new(Instant::parse(START).unwrap()));
        let random = Arc::new(SeededRandom::new(seed));
        let zone = BusinessZone::parse("Africa/Addis_Ababa").unwrap();
        let closing = ClosingTime::parse("00:00").unwrap();
        let settings = ledger::Settings::new(Chart::standard(), zone.clone(), closing);
        let ledger = Ledger::new(
            clock.clone(),
            random.clone(),
            Arc::new(Arc::new(settings)),
            Arc::new(ledger::EventOutbox),
        );
        let wallets = Wallets::new(
            ledger.clone(),
            clock.clone(),
            random.clone(),
            Arc::new(wallets::Settings::new(vec![etb()])),
            Arc::new(wallets::EventOutbox),
            Arc::new(Silent),
        )
        .with_levels(Arc::new(wallets::CellLevel::Normal));
        let outside = Arc::new(Outside::default());
        let parts = Parts {
            provider: NativeProvider::new(wallets.clone(), database.clone()),
            wallets: wallets.clone(),
            cell: CellId::parse(CELL).unwrap(),
            zone,
            closing,
            pricing: pricing::PricingLimits::new(clock.clone()),
            configuration: outside.clone(),
            directory: outside.clone(),
            screening: outside.clone(),
            pins: outside.clone(),
            guard: outside.clone(),
            ends: outside.clone(),
            clock: clock.clone(),
            random: random.clone(),
        };
        let mut world = Self {
            db,
            database,
            wallets,
            ledger,
            engine: Engine::new(parts.clone()),
            parts,
            outside,
            bank: LedgerAccountId::new(&*clock, &*random),
            clock,
            random,
            persons: Vec::new(),
            purse: Vec::new(),
            nth: AtomicU32::new(1),
        };
        world.turn_day("2026-03-10").await;
        world.accounts().await;
        world.ruled(500, daily);
        for _ in 0..persons {
            world.persons.push(Person {
                party: PartyId::new(&*world.clock, &*world.random),
                session: SessionId::new(&*world.clock, &*world.random),
                device: DeviceId::new(&*world.clock, &*world.random),
            });
        }
        for owner in 0..persons {
            world.open(owner, wallets::WalletPurpose::Main).await;
        }
        for owner in 0..second {
            world.open(owner, wallets::WalletPurpose::Goal).await;
        }
        world
    }

    async fn accounts(&mut self) {
        for (of_account, busy) in [("4000", true), ("2500.service", false), ("1000", false)] {
            let request = ledger::OpenAccountRequest {
                code: code(of_account),
                currency: etb(),
                owner_ref: None,
                policy: None,
                overdraft_limit: None,
                busy,
            };
            let account = self
                .context()
                .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                    self.ledger.open_account(tx, &request).await
                })
                .await
                .unwrap();
            self.bank = account.account.id;
        }
    }

    pub(crate) fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    pub(crate) fn next(&self) -> u32 {
        self.nth.fetch_add(1, Ordering::SeqCst)
    }

    pub(crate) fn ruled(&self, fee: i64, daily: i64) {
        let [p2p, own] = rules(fee, daily);
        let mut all = self.outside.rules.lock().unwrap();
        all.extend([("p2p_transfer", p2p), ("own_transfer", own)]);
    }

    pub(crate) async fn turn_day(&self, day: &str) {
        let day = BusinessDate::parse(day).unwrap();
        while self
            .context()
            .transaction(Cause::operation("ledger.TurnDay"), async |tx| {
                self.ledger.turn_day(tx, day).await
            })
            .await
            .unwrap()
            .is_some()
        {}
    }

    async fn open(&mut self, owner: usize, purpose: wallets::WalletPurpose) {
        let party = self.persons[owner].party;
        let nth = self.next();
        let opening = Opening {
            key: uuid(1_000_000 + nth),
            kind: wallets::WalletKind::Customer,
            purpose,
            currency: etb(),
            owner: EntityRef::parse(&party.to_string()).unwrap(),
            signing: None,
            holders: Vec::new(),
            evidence: Evidence {
                class: code("confirmation"),
                hash: [7; 32],
                confirmed_by: Some(party),
            },
        };
        let wallet = self
            .context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                self.wallets.open(tx, &opening).await
            })
            .await
            .unwrap()
            .wallet_id;
        let places = pricing::Places {
            customer: Some(pcode("XT")),
            outlet: None,
            seller: None,
        };
        let facts = pricing::Facts::default()
            .with(pricing::CodeField::Level, pcode("level2"))
            .with(pricing::CodeField::Assurance, pcode("AL2"))
            .with_number(pricing::NumberField::DeviceAgeHours, pricing::NEVER)
            .with_number(pricing::NumberField::SecurityEventHours, pricing::NEVER)
            .with_number(pricing::NumberField::RelationAgeHours, 100_000);
        let name = code(&format!("p{nth}"));
        let facts = WalletFacts {
            owner: party,
            number: format!("1000000000{nth:02}"),
            name: format!("Payee {nth}"),
            holders: vec![party],
            all_sign: false,
            limits: pricing::LimitSide {
                facts,
                places,
                keys: BTreeMap::from([
                    (pricing::Scope::Party, pcode(&party.to_string())),
                    (pricing::Scope::Wallet, pcode(name.as_str())),
                ]),
            },
        };
        let mut all = self.outside.wallets.lock().unwrap();
        all.insert(wallet.to_bytes(), facts);
        self.purse.push((wallet, owner));
    }

    /// Money from the institution, as an incoming payment would bring it.
    pub(crate) async fn fund(&self, wallet: usize, units: i64) -> Result<(), wallets::Fault> {
        let nth = self.next();
        let posting = LedgerPosting {
            source_key: code("unused"),
            movement_id: MovementId::new(&*self.clock, &*self.random),
            rule: code("transfer:1"),
            kind: code("transfer"),
            reverses: None,
            business_date: None,
            value_date: None,
            lines: Vec::new(),
            captures: Vec::new(),
        };
        let line = |place, side| Line {
            place,
            side,
            amount: money(units),
        };
        let lines = [
            line(Place::Account(self.bank), LedgerSide::Debit),
            line(Place::Wallet(self.purse[wallet].0), LedgerSide::Credit),
        ];
        let intent = ledger::Intent {
            module: ModuleName::parse("movement").unwrap(),
            key: code(&format!("fund{nth}")),
        };
        self.context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                self.wallets
                    .post(tx, &intent, posting.clone(), &lines, &[])
                    .await
            })
            .await
            .map(|_| ())
    }

    pub(crate) fn day(&self) -> String {
        let ms = self.clock.now().unix_millis() + OFFSET_MS;
        let text = Instant::from_unix_millis(ms).unwrap().to_string();
        text[..10].to_owned()
    }
}
