// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine over the real ledger, wallets and limits, on a database of its own.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, Code, Declared, Device, EntityRef, Hash,
    Principal, Session, Strength, UuidText,
};
use kit_db::{Cause, Context, Database};
use kit_ids::{
    ApprovalId, BusinessDate, BusinessZone, CellId, ClosingTime, DeviceId, FixedClock, Instant,
    LedgerAccountId, MovementId, PartyId, SeededRandom, SessionId, WalletId,
};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{Chart, Ledger, LedgerPosting, LedgerSide, ModuleName};
use movement::{
    Engine, Fault, Movement, MovementAmountMode, MovementEndpoint, MovementEndpointKind,
    MovementQuote, Parts, QuoteRequest, SubmitRequest, WalletFacts, op,
};
use pricing_limits as pricing;
use wallets::{Evidence, Line, NativeProvider, Opening, Place, Wallets};

pub(crate) const CELL: &str = "cel_01jv000000e00800000000000c";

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

/// A customer with a session, a device and a main wallet.
#[derive(Clone)]
pub(crate) struct Person {
    pub(crate) party: PartyId,
    pub(crate) session: SessionId,
    pub(crate) device: DeviceId,
    pub(crate) wallet: WalletId,
}

pub(crate) use crate::canonical::canonical;
pub(crate) use crate::store::Store;

pub(crate) use crate::outside::{Outside, Silent, rules};

pub(crate) struct World {
    pub(crate) db: Store,
    pub(crate) database: Database,
    pub(crate) wallets: Wallets,
    pub(crate) ledger: Ledger,
    pub(crate) engine: Engine,
    pub(crate) outside: Arc<Outside>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: Arc<SeededRandom>,
    pub(crate) accounts: [LedgerAccountId; 2],
    pub(crate) bank: LedgerAccountId,
    pub(crate) keys: AtomicU32,
}

/// Stands for an account until there is one.
fn placeholder() -> LedgerAccountId {
    LedgerAccountId::new(
        &FixedClock::new(Instant::from_unix_millis(0).unwrap()),
        &SeededRandom::new(1),
    )
}

pub(crate) fn key(nth: u32) -> UuidText {
    UuidText::parse(&format!("0192f0c1-0000-4000-8000-{nth:012}")).unwrap()
}

impl World {
    /// The engine over this database, without any rules, accounts or wallets yet.
    pub(crate) fn over(db: Store, seed: u64) -> (Self, Ledger) {
        let database = db.open();
        let start = Instant::parse("2026-03-10T09:00:00.000Z").unwrap();
        let clock = Arc::new(FixedClock::new(start));
        let random = Arc::new(SeededRandom::new(seed));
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
            Arc::new(wallets::Settings::new(vec![etb(), crate::fixtures::usd()])),
            Arc::new(Silent),
            Arc::new(Silent),
        )
        .with_levels(Arc::new(wallets::CellLevel::Normal));
        let outside = Arc::new(Outside::default());
        let engine = Engine::new(Parts {
            wallets: wallets.clone(),
            provider: NativeProvider::new(wallets.clone(), database.clone()),
            cell: CellId::parse(CELL).unwrap(),
            zone: BusinessZone::parse("Africa/Addis_Ababa").unwrap(),
            closing: ClosingTime::parse("00:00").unwrap(),
            pricing: pricing::PricingLimits::new(clock.clone()),
            configuration: outside.clone(),
            directory: outside.clone(),
            screening: outside.clone(),
            pins: outside.clone(),
            guard: outside.clone(),
            ends: outside.clone(),
            clock: clock.clone(),
            random: random.clone(),
        })
        .with_outbound(movement::Outbound {
            payees: outside.sea.clone(),
            gate: outside.sea.clone(),
            network: outside.sea.clone(),
        })
        .with_confirmers(outside.clone());
        let world = Self {
            db,
            database,
            wallets,
            ledger: ledger.clone(),
            engine,
            outside,
            clock,
            random,
            accounts: [placeholder(); 2],
            bank: placeholder(),
            keys: AtomicU32::new(1),
        };
        (world, ledger)
    }

    /// Opens the business days up to this one, as the job of the ledger does.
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

    /// The rules with this limit of a day.
    pub(crate) fn ruled(&mut self, daily: i64) {
        let [p2p, own] = rules(500, daily);
        self.outside.rules.lock().unwrap().extend([
            ("bank_transfer_out", p2p.clone()),
            ("bill_payment", p2p.clone()),
            ("cash_out", p2p.clone()),
            ("prepaid_purchase", p2p.clone()),
            ("airtime_purchase", p2p.clone()),
            ("instant_out", p2p.clone()),
            ("network_debit", p2p.clone()),
            ("remit_out", p2p.clone()),
            ("partner_payment", p2p.clone()),
            ("card_withdrawal", p2p.clone()),
            ("claim_transfer", p2p.clone()),
            ("merchant_payment", p2p.clone()),
            ("refund", own.clone()),
            ("bulk_payment", p2p.clone()),
            ("fx_conversion", own.clone()),
            ("p2p_transfer", p2p),
            ("savings_contribution", own.clone()),
            ("savings_withdrawal", own.clone()),
            ("cash_in", own.clone()),
            ("float_transfer", own.clone()),
            ("own_transfer", own),
        ]);
    }

    pub(crate) async fn new() -> Self {
        let db = TestDb::new(&crate::states::migrations()).await;
        let (mut world, _) = Self::over(Store::Own(db), 11);
        let database = world.database.clone();
        let mut context = kit_testdb::context(&database, "movement");
        world.turn_day("2026-03-10").await;
        let mut opened = Vec::new();
        for of_account in [
            "4000",
            "2500.service",
            "1000",
            "1110",
            "2400",
            "2410",
            "2420",
            "2050",
        ] {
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
                    world.ledger.open_account(tx, &request).await
                })
                .await
                .unwrap();
            opened.push(account.account.id);
        }
        for (of_account, currency) in [
            ("1400", etb()),
            ("1400", crate::fixtures::usd()),
            ("4100", etb()),
            ("2420", crate::fixtures::usd()),
        ] {
            let request = ledger::OpenAccountRequest {
                code: code(of_account),
                currency,
                owner_ref: None,
                policy: None,
                overdraft_limit: None,
                busy: false,
            };
            context
                .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                    world.ledger.open_account(tx, &request).await
                })
                .await
                .unwrap();
        }
        world.accounts = [opened[0], opened[1]];
        world.bank = opened[2];
        world.ruled(100_000_000);
        world
    }

    pub(crate) fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    pub(crate) fn next(&self) -> u32 {
        self.keys.fetch_add(1, Ordering::SeqCst)
    }

    /// Opens a wallet of this owner and records its facts.
    pub(crate) async fn wallet(&self, party: PartyId, purpose: wallets::WalletPurpose) -> WalletId {
        self.wallet_in(party, purpose, etb()).await
    }

    pub(crate) async fn wallet_in(
        &self,
        party: PartyId,
        purpose: wallets::WalletPurpose,
        currency: Currency,
    ) -> WalletId {
        let kind = wallets::WalletKind::Customer;
        let owner = party.to_string();
        self.wallet_of(party, &owner, kind, purpose, currency).await
    }

    pub(crate) async fn wallet_of(
        &self,
        party: PartyId,
        owner: &str,
        kind: wallets::WalletKind,
        purpose: wallets::WalletPurpose,
        currency: Currency,
    ) -> WalletId {
        let nth = self.next();
        let opening = Opening {
            key: key(1_000_000 + nth),
            kind,
            purpose,
            currency,
            owner: EntityRef::parse(owner).unwrap(),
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
        self.record(party, opened.wallet_id, nth);
        opened.wallet_id
    }

    /// Records the facts of the wallet that was the `nth` thing the world made.
    pub(crate) fn record(&self, party: PartyId, wallet: WalletId, nth: u32) {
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
        self.outside
            .wallets
            .lock()
            .unwrap()
            .insert(wallet.to_bytes(), facts);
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
        self.shift(Place::Account(self.bank), Place::Wallet(wallet), units)
            .await;
    }

    /// Books money from the bank into an account that belongs to no wallet.
    pub(crate) async fn book(&self, account: LedgerAccountId, units: i64) {
        self.shift(Place::Account(self.bank), Place::Account(account), units)
            .await;
    }

    /// Moves money between two wallets past the engine.
    pub(crate) async fn pay_out(&self, from: WalletId, to: WalletId, units: i64) {
        self.shift(Place::Wallet(from), Place::Wallet(to), units)
            .await;
    }

    /// The same for the account of this code and owner.
    pub(crate) async fn credit_owner(&self, of_account: &str, owner: &str, units: i64) {
        let id = self.db.ask(&format!(
            "SELECT id FROM ledger.account WHERE code = '{of_account}' AND owner_ref = '{owner}'"
        ));
        let id = u128::from_str_radix(&id.trim().replace('-', ""), 16).unwrap();
        let account = LedgerAccountId::from_bytes(id.to_be_bytes()).unwrap();
        self.book(account, units).await;
    }

    async fn shift(&self, from: Place, to: Place, units: i64) {
        self.posted(&[], from, to, units).await.unwrap();
    }

    /// Posts past the engine, as a taken-over one could try it, with these approvers.
    pub(crate) async fn posted(
        &self,
        approved_by: &[PartyId],
        from: Place,
        to: Place,
        units: i64,
    ) -> Result<(), wallets::Fault> {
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
        let lines = [line(from, LedgerSide::Debit), line(to, LedgerSide::Credit)];
        let intent = ledger::Intent {
            module: ModuleName::parse("movement").unwrap(),
            key: code(&format!("fund{nth}")),
        };
        self.context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                self.wallets
                    .post(tx, &intent, posting.clone(), &lines, approved_by)
                    .await
            })
            .await
            .map(drop)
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

    pub(crate) async fn open_account(&self, of_account: &str) {
        let request = ledger::OpenAccountRequest {
            code: code(of_account),
            currency: etb(),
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
            .unwrap();
    }

    pub(crate) fn wallet_number(&self, wallet: WalletId) -> String {
        let facts = self.outside.wallets.lock().unwrap();
        facts.get(&wallet.to_bytes()).unwrap().number.clone()
    }

    pub(crate) fn admitted<O: Declared>(
        &self,
        who: &Person,
        approval: Option<(&Hash, &str)>,
        of_key: UuidText,
    ) -> Result<Admitted<O>, kit_errors::GeneralError> {
        self.admitted_as(Caller::Customer, who, approval, of_key)
    }

    pub(crate) fn admitted_as<O: Declared>(
        &self,
        role: Caller,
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
        let principal = Principal::person(cell, Channel::App, role, session, approved)
            .unwrap()
            .on_device(Device {
                id: who.device,
                assurance: Assurance::Al3,
            });
        let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
        Admitted::check(&Call::new(principal, deadline).with_key(of_key))
    }

    pub(crate) fn guardians(&self, owner: PartyId, who: &[PartyId]) {
        let mut all = self.outside.guardians.lock().unwrap();
        all.extend(who.iter().map(|guardian| (owner, *guardian)));
    }

    pub(crate) async fn quote(
        &self,
        who: &Person,
        to: WalletId,
        units: i64,
    ) -> Result<MovementQuote, Fault> {
        self.quote_with(who, to, units, None).await
    }

    pub(crate) async fn quote_with(
        &self,
        who: &Person,
        to: WalletId,
        units: i64,
        second_person: Option<movement::MovementSecondPerson>,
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
            second_person,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
            counter: None,
            counter_receiver: None,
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
        self.submit_as(Caller::Customer, who, quote, (of_key, confirm))
            .await
    }

    pub(crate) async fn submit_as(
        &self,
        role: Caller,
        who: &Person,
        quote: &MovementQuote,
        (of_key, confirm): (UuidText, bool),
    ) -> Result<Movement, Fault> {
        let (hash, act) = self.seen(quote);
        let admitted = self
            .admitted_as::<op::Submit>(role, who, Some((&hash, &act)), of_key)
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
        let canonical = canonical(quote);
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
}
