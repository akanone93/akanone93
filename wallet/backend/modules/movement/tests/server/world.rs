// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine over the real ledger, wallets and limits, on a database of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, Code, Declared, Device, EntityRef, Hash,
    Principal, Session, Strength, UuidText,
};
use kit_db::{Cause, Context, Database, DbError, Tx, Work};
use kit_ids::{
    ApprovalId, BusinessDate, BusinessZone, CellId, ClosingTime, DeviceId, FixedClock, Instant,
    LedgerAccountId, MovementId, PartyId, SeededRandom, SessionId, WalletId,
};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{Chart, Ledger, LedgerEvent, LedgerPosting, LedgerSide, ModuleName};
use movement::{
    Configuration, Directory, Engine, Fault, Movement, MovementAmountMode, MovementEndpoint,
    MovementEndpointKind, MovementQuote, Parts, QuoteRequest, Rules, Screened, Screening,
    SubmitRequest, WalletFacts, op,
};
use pricing_limits as pricing;
use wallets::{Evidence, Line, Opening, Place, Wallets};

pub(crate) const CELL: &str = "cel_01jv000000e00800000000000c";

fn pcode(text: &str) -> pricing::Code {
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

struct Silent;

impl ledger::Outbox for Silent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: LedgerEvent) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

impl wallets::Outbox for Silent {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: String,
        _: wallets::WalletEvent,
    ) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

/// The parts that the engine does not own, changeable by a test.
#[derive(Default)]
pub(crate) struct Outside {
    pub(crate) rules: Mutex<BTreeMap<&'static str, Rules>>,
    pub(crate) wallets: Mutex<BTreeMap<[u8; 16], WalletFacts>>,
    /// 0 clear, 1 refused, 2 no answer.
    pub(crate) screen: AtomicU8,
    pub(crate) screened: AtomicU32,
}

impl Configuration for Outside {
    fn rules(&self, movement_type: &str, _: Currency) -> Option<Rules> {
        self.rules.lock().unwrap().get(movement_type).cloned()
    }
}

impl Directory for Outside {
    fn wallet<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError> {
        let found = self
            .wallets
            .lock()
            .unwrap()
            .get(&wallet.to_bytes())
            .cloned();
        Box::pin(async move { Ok(found) })
    }
}

impl Screening for Outside {
    fn screen<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
        _: Money,
    ) -> Work<'t, Screened, DbError> {
        self.screened.fetch_add(1, Ordering::SeqCst);
        let answer = match self.screen.load(Ordering::SeqCst) {
            0 => Screened::Clear,
            1 => Screened::Refused,
            _ => Screened::Missing,
        };
        Box::pin(async move { Ok(answer) })
    }
}

/// The charge of a p2p transfer: a fixed fee paid by the sender and a tax of 15 % on it.
#[expect(clippy::too_many_lines, reason = "one set of rules, read as a whole")]
pub(crate) fn rules(fee: i64, daily: i64, accounts: [LedgerAccountId; 2]) -> [Rules; 2] {
    let tax = pricing::Tax {
        code: pcode("service"),
        place: pricing::PlaceMark::Home,
        when: pricing::Condition::always(),
        base: pricing::TaxBase::Fee,
        value: pricing::TaxValue::Share(kit_money::Ppm::new(150_000).unwrap()),
        threshold: Vec::new(),
        payer: pricing::TaxPayer::PayerOfFee,
        account: pcode("2500"),
    };
    let zone = pricing::LocalZone::with_rule("<+03>-3").unwrap();
    let home = pricing::PlaceRules {
        zone,
        taxes: vec![tax],
        limits: Vec::new(),
        fees_max: Vec::new(),
        fees_not_above: Vec::new(),
        increase_notice_days: 45,
        raise_delay_hours: 24,
    };
    let calendar = pricing::Calendar::new(home.zone.clone(), 1).unwrap();
    let packs = pricing::Packs::new(pcode("XT"), BTreeMap::from([(pcode("XT"), home)])).unwrap();
    let texts =
        |list: &[&str]| -> BTreeSet<pricing::Code> { list.iter().copied().map(pcode).collect() };
    let allowed: Vec<pricing::Allowed> = ["p2p_transfer", "own_transfer"]
        .into_iter()
        .map(|kind| pricing::Allowed {
            movement_type: pcode(kind),
            currency: etb(),
            received_currency: None,
            channels: texts(&["app"]),
            roles: texts(&["customer"]),
            levels: texts(&["level2"]),
            amounts: (1, 1_000_000_000),
        })
        .collect();
    let rule = |name: &str, kind: &str, charges| pricing::FeeRule {
        code: pcode(name),
        currency: etb(),
        when: pricing::Condition::is(pricing::CodeField::MovementType, [pcode(kind)]),
        charges,
        free: None,
        give_back: pricing::GiveBack::Full,
    };
    let charge = pricing::Charge {
        code: pcode("transfer_fee"),
        tariff: pricing::Tariff {
            kind: pricing::TariffKind::Fixed(fee),
            minimum: None,
            maximum: None,
        },
        payer: pricing::ChargePayer::One(pricing::Payer::Source),
    };
    let effective_from = Instant::parse("2026-01-01T00:00:00.000Z").unwrap();
    let schedule = pricing::FeeSchedule {
        code: pcode("fees"),
        version: 1,
        effective_from,
        rules: vec![
            rule("p2p", "p2p_transfer", vec![charge]),
            rule("own", "own_transfer", Vec::new()),
        ],
    };
    let fees = pricing::CheckedFees::check(schedule, &allowed, &packs).unwrap();
    let limit = pricing::Limit {
        code: pcode("daily"),
        measure: pricing::Measure::Amount,
        scope: pricing::Scope::Party,
        side: pricing::Side::Source,
        period: pricing::Period::Day,
        group: pricing::Group {
            code: pcode("all"),
            movement_types: None,
        },
        when: pricing::Condition::always(),
        minimum: None,
        maximum: Some(daily),
        currency: Some(etb()),
        effect: pricing::Effect::Refuse,
        owner: pricing::Owner::Institution,
        frees_on_return: true,
        hours: None,
    };
    let set = pricing::LimitSet {
        code: pcode("limits"),
        version: 1,
        effective_from,
        limits: vec![limit],
        own_groups: Vec::new(),
        own_currency: etb(),
    };
    let limits = pricing::LimitRules::check(set, &allowed, packs.clone(), calendar).unwrap();
    let one = Rules {
        fees: Arc::new(fees),
        packs: Arc::new(packs),
        limits: Arc::new(limits),
        rates: pricing::ReferenceRates::default(),
        fee_account: accounts[0],
        tax_account: accounts[1],
        approve_plus_from: None,
        quote_lifetime_ms: 120_000,
        duplicate_window_ms: 600_000,
    };
    [one.clone(), one]
}

/// A customer with a session, a device and a main wallet.
#[derive(Clone)]
pub(crate) struct Person {
    pub(crate) party: PartyId,
    pub(crate) session: SessionId,
    pub(crate) device: DeviceId,
    pub(crate) wallet: WalletId,
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) database: Database,
    pub(crate) wallets: Wallets,
    pub(crate) engine: Engine,
    pub(crate) outside: Arc<Outside>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: Arc<SeededRandom>,
    pub(crate) accounts: [LedgerAccountId; 2],
    pub(crate) bank: LedgerAccountId,
    keys: AtomicU32,
}

pub(crate) fn key(nth: u32) -> UuidText {
    UuidText::parse(&format!("0192f0c1-0000-4000-8000-{nth:012}")).unwrap()
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(&crate::states::migrations()).await;
        let database = db.open("engine", kit_testdb::LIMITS);
        let start = Instant::parse("2026-03-10T09:00:00.000Z").unwrap();
        let clock = Arc::new(FixedClock::new(start));
        let random = Arc::new(SeededRandom::new(11));
        let settings = ledger::Settings::new(
            Chart::standard(),
            BusinessZone::parse("Africa/Addis_Ababa").unwrap(),
            ClosingTime::parse("00:00").unwrap(),
        );
        let ledger = Ledger::new(
            clock.clone(),
            random.clone(),
            Arc::new(Arc::new(settings)),
            Arc::new(Silent),
        );
        let wallets = Wallets::new(
            ledger.clone(),
            clock.clone(),
            random.clone(),
            Arc::new(wallets::Settings::new(vec![etb()])),
            Arc::new(Silent),
        );
        let outside = Arc::new(Outside::default());
        let engine = Engine::new(Parts {
            wallets: wallets.clone(),
            pricing: pricing::PricingLimits::new(clock.clone()),
            configuration: outside.clone(),
            directory: outside.clone(),
            screening: outside.clone(),
            clock: clock.clone(),
            random: random.clone(),
        });
        let mut context = kit_testdb::context(&database, "movement");
        let day = BusinessDate::parse("2026-03-10").unwrap();
        while context
            .transaction(Cause::operation("ledger.TurnDay"), async |tx| {
                ledger.turn_day(tx, day).await
            })
            .await
            .unwrap()
            .is_some()
        {}
        let mut opened = Vec::new();
        for of_account in ["4000", "2500", "1000"] {
            let request = ledger::OpenAccountRequest {
                code: code(of_account),
                currency: etb(),
                owner_ref: None,
                policy: None,
                overdraft_limit: None,
                busy: false,
            };
            let account = context
                .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                    ledger.open_account(tx, &request).await
                })
                .await
                .unwrap();
            opened.push(account.account.id);
        }
        let accounts = [opened[0], opened[1]];
        let [p2p, own] = rules(500, 100_000_000, accounts);
        outside
            .rules
            .lock()
            .unwrap()
            .extend([("p2p_transfer", p2p), ("own_transfer", own)]);
        Self {
            db,
            database,
            wallets,
            engine,
            outside,
            clock,
            random,
            accounts,
            bank: opened[2],
            keys: AtomicU32::new(1),
        }
    }

    pub(crate) fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    pub(crate) fn next(&self) -> u32 {
        self.keys.fetch_add(1, Ordering::SeqCst)
    }

    /// Opens a wallet of this owner and records its facts.
    pub(crate) async fn wallet(&self, party: PartyId, purpose: wallets::WalletPurpose) -> WalletId {
        let nth = self.next();
        let opening = Opening {
            key: key(1_000_000 + nth),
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
        let opened = self
            .context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                self.wallets.open(tx, &opening).await
            })
            .await
            .unwrap();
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
            name: format!("Payee \"{nth}\""),
            limits: pricing::LimitSide {
                facts,
                places,
                keys: BTreeMap::from([
                    (pricing::Scope::Party, pcode(&party.to_string())),
                    (pricing::Scope::Wallet, pcode(name.as_str())),
                ]),
            },
        };
        self.outside
            .wallets
            .lock()
            .unwrap()
            .insert(opened.wallet_id.to_bytes(), facts);
        opened.wallet_id
    }

    /// A customer whose main wallet holds this much.
    pub(crate) async fn person(&self, units: i64) -> Person {
        let party = PartyId::new(&*self.clock, &*self.random);
        let wallet = self.wallet(party, wallets::WalletPurpose::Main).await;
        if units > 0 {
            self.fund(wallet, units).await;
        }
        Person {
            party,
            session: SessionId::new(&*self.clock, &*self.random),
            device: DeviceId::new(&*self.clock, &*self.random),
            wallet,
        }
    }

    pub(crate) async fn fund(&self, wallet: WalletId, units: i64) {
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
            line(Place::Wallet(wallet), LedgerSide::Credit),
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
            .unwrap();
    }

    pub(crate) async fn available(&self, wallet: WalletId) -> i64 {
        self.context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                self.wallets.balance(tx, wallet).await
            })
            .await
            .unwrap()
            .available
            .minor_units()
    }

    pub(crate) fn admitted<O: Declared>(
        &self,
        who: &Person,
        approval: Option<(&Hash, &str)>,
        of_key: UuidText,
    ) -> Result<Admitted<O>, kit_errors::GeneralError> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let session = Session::proven(
            who.session,
            who.party,
            Hash::parse(&"ab".repeat(32)).unwrap(),
        );
        let approved = approval.map(|(content, act)| {
            let id = ApprovalId::new(&*self.clock, &*self.random);
            #[expect(
                clippy::disallowed_methods,
                reason = "the test stands for the request layer"
            )]
            let approved = Approved::proven(id, Strength::Approve, code(act), content.clone());
            approved
        });
        let cell = CellId::parse(CELL).unwrap();
        let principal = Principal::person(cell, Channel::App, Caller::Customer, session, approved)
            .unwrap()
            .on_device(Device {
                id: who.device,
                assurance: Assurance::Al3,
            });
        let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
        Admitted::check(&Call::new(principal, deadline).with_key(of_key))
    }

    pub(crate) async fn quote(
        &self,
        who: &Person,
        to: WalletId,
        units: i64,
    ) -> Result<MovementQuote, Fault> {
        let kind = if self.outside.wallets.lock().unwrap()[&to.to_bytes()].owner == who.party {
            "own_transfer"
        } else {
            "p2p_transfer"
        };
        let endpoint = |wallet: WalletId| MovementEndpoint {
            kind: MovementEndpointKind::Wallet,
            reference: Some(EntityRef::parse(&wallet.to_string()).unwrap()),
            account_id: None,
            account_code: None,
        };
        let request = QuoteRequest {
            movement_type: code(kind),
            source: endpoint(who.wallet),
            destination: endpoint(to),
            amount_mode: MovementAmountMode::Send,
            amount: money(units),
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
        };
        let admitted = self
            .admitted::<op::Quote>(who, None, key(self.next()))
            .unwrap();
        let answer = self
            .engine
            .quote(&mut self.context(), &admitted, request)
            .await?;
        Ok(answer.quote)
    }

    /// Submits with the approval of exactly the content of the quote, as `identity` would see
    /// it: its canonical bytes are hashed here a second time.
    pub(crate) async fn submit(
        &self,
        who: &Person,
        quote: &MovementQuote,
        of_key: UuidText,
        confirm: bool,
    ) -> Result<Movement, Fault> {
        let (hash, act) = self.seen(quote);
        let admitted = self
            .admitted::<op::Submit>(who, Some((&hash, &act)), of_key)
            .unwrap();
        let request = SubmitRequest {
            quote_id: quote.quote_id,
            proofs: Vec::new(),
            confirm_duplicate: confirm,
            note_ref: None,
        };
        let answer = self
            .engine
            .submit(&mut self.context(), &admitted, request)
            .await?;
        Ok(answer.movement)
    }

    /// The hash and act of the content of a quote, written by the database from its members,
    /// independently of the function of the engine.
    pub(crate) fn seen(&self, quote: &MovementQuote) -> (Hash, String) {
        let content = quote.content.as_ref().unwrap();
        let escaped = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        let rows: Vec<String> = content
            .rows
            .iter()
            .map(|row| {
                let value = row.value.reveal_for(&Signing);
                format!(
                    "{{\"key\":\"{}\",\"type\":\"{}\",\"value\":\"{}\"}}",
                    row.key.as_str(),
                    row.r#type.as_str(),
                    escaped(value)
                )
            })
            .collect();
        let canonical = format!(
            "{{\"act\":\"{}\",\"ref\":\"{}\",\"rows\":[{}],\"until\":\"{}\",\"v\":\"1\"}}",
            content.act.as_str(),
            quote.quote_id,
            rows.join(","),
            content.until
        );
        let hash = self.db.ask(&format!(
            "SELECT encode(sha256(convert_to('{}', 'UTF8')), 'hex')",
            canonical.replace('\'', "''")
        ));
        (
            Hash::parse(hash.trim()).unwrap(),
            content.act.as_str().to_owned(),
        )
    }

    /// Sends money and expects the engine to answer with a movement.
    pub(crate) async fn pay(&self, who: &Person, to: WalletId, units: i64) -> Movement {
        let quote = self.quote(who, to, units).await.unwrap();
        self.submit(who, &quote, key(self.next()), true)
            .await
            .unwrap()
    }

    /// What must hold after every case: the ledger sums to zero, no hold stays, and every
    /// movement, its journal, limits and event fit together (MOV-015).
    pub(crate) fn consistent(&self) {
        let checks = [
            "SELECT coalesce(sum(CASE WHEN side = 'debit' THEN amount ELSE -amount END), 0) \
             FROM ledger.line",
            "SELECT count(*) FROM ledger.hold WHERE amount <> captured + released",
            "SELECT count(*) FROM movement.movement AS m WHERE (m.state = 'completed') <> \
             ((SELECT count(*) FROM ledger.journal AS j WHERE j.movement_id = m.id) = 1)",
            "SELECT count(*) FROM movement.movement AS m WHERE (m.state = 'completed') <> \
             EXISTS (SELECT FROM pricing.reservations AS r WHERE r.movement_id = m.id \
             AND r.state = 'confirmed')",
            "SELECT count(*) FROM pricing.reservations WHERE state = 'reserved'",
            "SELECT abs((SELECT count(*) FROM movement.kit_outbox) - (SELECT count(*) FROM \
             movement.movement WHERE state IN ('completed', 'refused')))",
            "SELECT (SELECT count(*) FROM movement.kit_outbox) \
             - (SELECT count(DISTINCT subject) FROM movement.kit_outbox)",
        ];
        for check in checks {
            assert_eq!(self.db.ask(check).trim(), "0", "{check}");
        }
    }

    pub(crate) fn count(&self, what: &str) -> String {
        self.db
            .ask(&format!("SELECT count(*) FROM {what}"))
            .trim()
            .to_owned()
    }
}

struct Signing;

impl kit_class::Purpose for Signing {
    fn name(&self) -> &'static str {
        "movement.test"
    }
}
