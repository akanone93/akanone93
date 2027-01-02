// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Movements through the engine as the program composes it, over the snapshot of the server of
//! configuration and the real program of `risk`. The test stands for the request layer of a
//! customer: no program can hand an approval on yet.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, Code, Declared, Device, EntityRef, Hash,
    Principal, Session, Strength, UuidText,
};
use kit_db::{Cause, Context, Database};
use kit_ids::{
    ApprovalId, BusinessDate, CellId, Clock, DeviceId, Instant, LedgerAccountId, MovementId,
    PartyId, SessionId, SystemClock, SystemRandom, WalletId,
};
use kit_money::{Currency, Money};
use ledger::{LedgerPosting, LedgerSide, ModuleName};
use movement::{
    Engine, Fault, Movement, MovementAmountMode, MovementEndpoint, MovementEndpointKind,
    MovementQuote, MovementState, QuoteRequest, SubmitRequest, op,
};
use wallets::{CellLevel, Evidence, Line, Opening, Place, Wallets};

use crate::composed::{NoStops, engine};
use crate::persons;
use crate::world::{CELL, CURRENCY, World};

#[path = "../../../../modules/movement/tests/server/canonical.rs"]
mod canonical;

struct Person {
    party: PartyId,
    session: SessionId,
    device: DeviceId,
    wallet: WalletId,
}

struct Bench<'w> {
    world: &'w World,
    database: Database,
    engine: Engine,
    ledger: ledger::Ledger,
    wallets: Wallets,
    bank: LedgerAccountId,
    keys: AtomicU32,
}

fn key(nth: u32) -> UuidText {
    UuidText::parse(&format!("0192f0c1-0000-4000-8000-{nth:012}")).unwrap()
}

fn word(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn money(units: i64) -> Money {
    Money::new(Currency::parse(CURRENCY).unwrap(), units)
}

impl Bench<'_> {
    fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    fn next(&self) -> UuidText {
        key(self.keys.fetch_add(1, Ordering::SeqCst))
    }

    async fn person(&self, units: i64) -> Person {
        self.holder("PARTY_LEVEL_LEVEL1", units).await
    }

    async fn customer_with_wallet(&self, units: i64) -> Person {
        self.holder("PARTY_LEVEL_LEVEL0", units).await
    }

    async fn holder(&self, level: &str, units: i64) -> Person {
        let party = self.customer(level).await;
        let opening = Opening {
            key: self.next(),
            kind: wallets::WalletKind::Customer,
            purpose: wallets::WalletPurpose::Main,
            currency: money(0).currency(),
            owner: EntityRef::parse(&party.to_string()).unwrap(),
            signing: None,
            holders: Vec::new(),
            evidence: Evidence {
                class: word("confirmation"),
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
        if units > 0 {
            self.fund(wallet, units).await;
        }
        Person {
            party,
            session: SessionId::new(&SystemClock, &SystemRandom),
            device: DeviceId::new(&SystemClock, &SystemRandom),
            wallet,
        }
    }

    /// A person of `people` with this level.
    async fn customer(&self, level: &str) -> PartyId {
        let n = self.keys.fetch_add(1, Ordering::SeqCst);
        let party = persons::create(&self.world.db, n).await;
        self.level(party, level).await;
        persons::activate(&self.world.db, party).await;
        party
    }

    async fn level(&self, party: PartyId, level: &str) {
        persons::set_level(&self.world.db, party, level).await;
    }

    async fn fund(&self, wallet: WalletId, units: i64) {
        let posting = LedgerPosting {
            source_key: word("unused"),
            movement_id: MovementId::new(&SystemClock, &SystemRandom),
            rule: word("transfer:1"),
            kind: word("transfer"),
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
            key: word(&format!("fund{}", self.keys.fetch_add(1, Ordering::SeqCst))),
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

    async fn available(&self, person: &Person) -> i64 {
        self.context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                self.wallets.balance(tx, person.wallet).await
            })
            .await
            .unwrap()
            .available
            .minor_units()
    }

    fn admitted<O: Declared>(
        who: &Person,
        approval: Option<(&Hash, &str)>,
        of_key: UuidText,
    ) -> Admitted<O> {
        let session = Session::proven(
            who.session,
            who.party,
            Hash::parse(&"ab".repeat(32)).unwrap(),
        );
        let approved = approval.map(|(content, act)| {
            let id = ApprovalId::new(&SystemClock, &SystemRandom);
            Approved::proven(id, Strength::Approve, word(act), content.clone())
        });
        let cell = CellId::parse(CELL).unwrap();
        let principal = Principal::person(cell, Channel::App, Caller::Customer, session, approved)
            .unwrap()
            .on_device(Device {
                id: who.device,
                assurance: Assurance::Al3,
            });
        let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
        Admitted::check(&Call::new(principal, deadline).with_key(of_key)).unwrap()
    }

    async fn quote(&self, from: &Person, to: &Person, units: i64) -> Result<MovementQuote, Fault> {
        let endpoint = |wallet: WalletId| MovementEndpoint {
            kind: MovementEndpointKind::Wallet,
            reference: Some(EntityRef::parse(&wallet.to_string()).unwrap()),
            account_id: None,
            account_code: None,
        };
        let request = QuoteRequest {
            movement_type: word("p2p_transfer"),
            source: endpoint(from.wallet),
            destination: endpoint(to.wallet),
            amount_mode: MovementAmountMode::Send,
            amount: money(units),
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
            counter: None,
            counter_receiver: None,
        };
        let admitted = Self::admitted::<op::Quote>(from, None, self.next());
        let answer = self
            .engine
            .quote(&mut self.context(), &admitted, request)
            .await?;
        Ok(answer.quote)
    }

    async fn submit(
        &self,
        who: &Person,
        quote: &MovementQuote,
        of_key: UuidText,
    ) -> Result<Movement, Fault> {
        let content = quote.content.as_ref().unwrap();
        let hash = digest(&SHA256, canonical::canonical(quote).as_bytes());
        let hex = crate::world::hex(hash.as_ref());
        let hash = Hash::parse(&hex).unwrap();
        let act = content.act.as_str().to_owned();
        let admitted = Self::admitted::<op::Submit>(who, Some((&hash, &act)), of_key);
        let request = SubmitRequest {
            quote_id: quote.quote_id,
            proofs: Vec::new(),
            confirm_duplicate: true,
            note_ref: None,
        };
        let answer = self
            .engine
            .submit(&mut self.context(), &admitted, request)
            .await?;
        Ok(answer.movement)
    }

    fn movements(&self) -> String {
        self.world
            .db
            .ask("SELECT count(*) || ' ' || count(*) FILTER (WHERE state = 'completed') FROM movement.movement")
    }

    async fn start(world: &World) -> Bench<'_> {
        let (database, engine, ledger) = engine(world).await;
        let wallets = Wallets::new(
            ledger.clone(),
            Arc::new(SystemClock),
            Arc::new(SystemRandom),
            Arc::new(wallets::Settings::new(vec![money(0).currency()])),
            Arc::new(wallets::EventOutbox),
            Arc::new(NoStops),
        )
        .with_levels(Arc::new(CellLevel::Normal));
        let mut context = kit_testdb::context(&database, "movement");
        let today: String = SystemClock.now().to_string().chars().take(10).collect();
        let today = BusinessDate::parse(&today).unwrap();
        while context
            .transaction(Cause::operation("ledger.TurnDay"), async |tx| {
                ledger.turn_day(tx, today).await
            })
            .await
            .unwrap()
            .is_some()
        {}
        let mut opened = Vec::new();
        for of_account in ["4000", "2500.tide_tax", "2500.service_tax", "1000"] {
            let request = ledger::OpenAccountRequest {
                code: word(of_account),
                currency: money(0).currency(),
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
        Bench {
            world,
            database,
            engine,
            ledger,
            wallets,
            bank: opened[3],
            keys: AtomicU32::new(1),
        }
    }
}

pub async fn movements(world: &mut World) {
    let risk = world.start_risk();
    let people = world.start_people();
    let bench = Bench::start(world).await;
    let (payer, payee) = (bench.person(100_000).await, bench.person(0).await);

    // From quote to completed: amount, fee and tax are lines of their own.
    let quote = bench.quote(&payer, &payee, 10_000).await.unwrap();
    let first = bench.next();
    let done = bench.submit(&payer, &quote, first.clone()).await.unwrap();
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(bench.available(&payee).await, 10_000);
    // Each tax has its own account under `2500`, and together they are what was paid.
    let tax = |name: &str| {
        let sum = format!(
            "SELECT coalesce(sum(l.amount), 0) FROM ledger.line AS l JOIN ledger.account AS a ON a.id = l.account_id WHERE a.code = '2500.{name}'"
        );
        world.db.ask(&sum).parse::<i64>().unwrap()
    };
    let (tide, service) = (tax("tide_tax"), tax("service_tax"));
    assert!(tide > 0 && service > 0, "{tide} {service}");
    let paid = 100_000 - 10_000 - 500 - tide - service;
    assert_eq!(bench.available(&payer).await, paid);
    let sum = world.db.ask(
        "SELECT sum(CASE side WHEN 'debit' THEN amount ELSE -amount END) || ' ' || count(*) FROM ledger.line",
    );
    assert!(sum.starts_with("0 "), "{sum}");
    assert_eq!(bench.movements(), "1 1");

    // A repeat under the same key answers the same movement; with another quote it is refused.
    let again = bench.submit(&payer, &quote, first.clone()).await.unwrap();
    assert_eq!(again.movement_id, done.movement_id);
    let other = bench.quote(&payer, &payee, 20_000).await.unwrap();
    assert!(bench.submit(&payer, &other, first).await.is_err());
    assert_eq!(bench.movements(), "1 1");
    assert_eq!(bench.available(&payee).await, 10_000);

    // What happened is in the outbox, in the transaction of the change.
    for (schema, kind) in [
        ("ledger", "ledger.journalPosted.v1"),
        ("wallet", "wallet.opened.v1"),
        ("movement", "movement.completed.v1"),
    ] {
        let sql = format!("SELECT count(*) FROM {schema}.kit_outbox WHERE kind = '{kind}'");
        assert_ne!(world.db.ask(&sql), "0", "{kind}");
    }

    // Two payments at once from a balance that covers one.
    let (poor, shop) = (bench.person(30_000).await, bench.person(0).await);
    let one = bench.quote(&poor, &shop, 20_000).await.unwrap();
    let two = bench.quote(&poor, &shop, 20_001).await.unwrap();
    let (a, b) = tokio::join!(
        bench.submit(&poor, &one, bench.next()),
        bench.submit(&poor, &two, bench.next()),
    );
    let completed = [a, b]
        .into_iter()
        .filter(|r| {
            r.as_ref()
                .is_ok_and(|m| m.state == MovementState::Completed)
        })
        .count();
    assert_eq!(completed, 1);
    assert!(bench.available(&poor).await >= 0);

    // A hard stop between storing and booking, and a repeat with the same key: one movement.
    let stopped = bench.quote(&payer, &payee, 3_000).await.unwrap();
    let of_stop = bench.next();
    let before = bench.available(&payee).await;
    bench.engine.stop_at(1);
    let first_try = bench.submit(&payer, &stopped, of_stop.clone()).await;
    assert!(first_try.is_err());
    bench.engine.stop_at(0);
    let (database, engine_again, _) = engine(world).await;
    let mut context = kit_testdb::context(&database, "movement");
    let later = SystemClock.now().unix_millis() + 60_000;
    engine_again.resume(&mut context, later, 10).await.unwrap();
    let repeated = bench.submit(&payer, &stopped, of_stop).await.unwrap();
    assert_eq!(repeated.state, MovementState::Completed);
    assert_eq!(bench.available(&payee).await, before + 3_000);

    // A person without a level pays nothing and is paid nothing.
    let unknown = bench.customer_with_wallet(50_000).await;
    assert!(bench.quote(&unknown, &payee, 100).await.is_err());
    assert!(bench.quote(&payer, &unknown, 100).await.is_err());

    let rich = bench.person(2_000_000).await;
    let quote = bench.quote(&rich, &payee, 100).await.unwrap();
    bench.submit(&rich, &quote, bench.next()).await.unwrap();

    // A level that is lowered is refused at the next quote.
    bench.level(rich.party, "PARTY_LEVEL_LEVEL0").await;
    assert!(bench.quote(&rich, &payee, 100).await.is_err());

    // `people` away: everybody is unknown.
    let asked = bench.quote(&payer, &payee, 100).await.unwrap();
    drop(people);
    assert!(bench.quote(&payer, &payee, 101).await.is_err());
    let answer = bench.submit(&payer, &asked, bench.next()).await;
    assert!(!answer.is_ok_and(|m| m.state == MovementState::Completed));
    let _people = world.start_people();

    // `risk` away: refused, nothing booked.
    drop(risk);
    let held = bench.available(&payer).await;
    let lines = world.db.ask("SELECT count(*) FROM ledger.line");
    let asked = bench.quote(&payer, &payee, 4_000).await.unwrap();
    let answer = bench.submit(&payer, &asked, bench.next()).await;
    assert!(!answer.is_ok_and(|m| m.state == MovementState::Completed));
    assert_eq!(bench.available(&payer).await, held);
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.line"), lines);
}
