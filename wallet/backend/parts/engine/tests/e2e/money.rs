// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Movements through the engine as the program composes it, over the snapshot of the server of
//! configuration and the real program of `risk`. The test stands for the request layer of a
//! customer: no program can hand an approval on yet.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::digest::{SHA256, digest};
use configuration::pack::Pack;
use configuration::sign::Cell;
use configuration::{Reader, WatchSnapshotsResponse};
use engine_part::{
    Compiler, Core, Current, Follower, NoGuard, NoPin, Outside, Risk, Seal, Silent, compose, trust,
};
use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, Code, Declared, Device, EntityRef, Hash,
    Module, Principal, Session, Strength, UuidText, Wire,
};
use kit_db::{Cause, Context, Database, DbError, Tx, Work};
use kit_ids::{
    ApprovalId, BusinessDate, BusinessZone, CellId, Clock, ClosingTime, DeviceId, Instant,
    LedgerAccountId, MovementId, PartyId, SessionId, SystemClock, SystemRandom, WalletId,
};
use kit_money::{Currency, Money};
use kit_program::ask::Asking;
use kit_program::tls::FolderSource;
use ledger::{LedgerPosting, LedgerSide, ModuleName};
use movement::{
    Ends, EndsPage, Engine, Fault, Movement, MovementAmountMode, MovementEndpoint,
    MovementEndpointKind, MovementQuote, MovementState, NoAnswer, QuoteRequest, Screened,
    Screening, SubmitRequest, op,
};
use wallets::{CellLevel, Evidence, Line, Opening, Place, Wallets};

use crate::world::{CELL, CURRENCY, INSTITUTION, World, part};

#[path = "../../../../modules/movement/tests/server/canonical.rs"]
mod canonical;

/// Nothing has ended; `identity` is not in this test.
struct NothingEnded;

impl Ends for NothingEnded {
    fn since<'a>(&'a self, _: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        Box::pin(async {
            Ok(EndsPage {
                ended: Vec::new(),
                position: "0".to_owned(),
                more: false,
            })
        })
    }
}

/// Stands for `risk` where a movement is to complete: the real program answers no write in
/// this installation.
struct Allows;

impl Screening for Allows {
    fn screen<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
        _: Money,
    ) -> Work<'t, Screened, DbError> {
        Box::pin(async { Ok(Screened::Clear) })
    }
}

/// No wallet of this test is under a legal stop.
struct NoStops;

impl wallets::Stops for NoStops {
    fn holds<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: &'t wallets::About,
    ) -> Work<'t, Option<bool>, DbError> {
        Box::pin(async { Ok(Some(false)) })
    }
}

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

fn money(units: i64) -> Money {
    Money::new(Currency::parse(CURRENCY).unwrap(), units)
}

async fn engine(world: &World, real: bool) -> (Database, Engine, ledger::Ledger) {
    let folder = &world.folder;
    let read = |name: &str| std::fs::read(folder.join(name)).unwrap();
    let pack = Pack::load(&read("pack.json"), Some(&read("base.json"))).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let cell = CellId::parse(CELL).unwrap();
    let of_cell = Cell {
        id: cell,
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    };
    let compiler = Compiler {
        pack: pack.clone(),
        clock: clock.clone(),
        currency: money(0).currency(),
    };
    let reader = Arc::new(Reader::empty(
        pack.clone(),
        Arc::new(compiler),
        clock.clone(),
        Arc::new(trust(&folder.join("keys"), of_cell).unwrap()),
    ));
    let own = part(Module::Movement);
    let source = Arc::new(FolderSource::new(world.certificates(own)));
    let home = crate::world::home(own);
    let follower = Follower::new(home, source.clone(), world.config_at).unwrap();
    // A snapshot with one changed limit under the old signatures is not taken.
    let mut wire = follower.ask(&reader).await.unwrap().write();
    let snapshots = wire["snapshots"].as_array_mut().unwrap();
    for snapshot in snapshots {
        for document in snapshot["documents"].as_array_mut().unwrap() {
            if document["kind"] == "fees" {
                let text = r#"{"code":"std","version":1,"effectiveFrom":"2026-01-01T00:00:00.000Z","rules":[]}"#;
                document["content"] = base64(text).into();
            }
        }
    }
    let answer = WatchSnapshotsResponse::accept(wire).unwrap();
    assert!(reader.follow(&answer).is_err());
    assert!(!reader.ready());
    while !reader.ready() {
        follower.follow(&reader).await;
    }
    let asking = Asking::new(Module::Movement, home, source, Arc::new(SystemClock)).reaching(
        Module::Risk,
        world.risk_at,
        "wallet.v1.RiskService",
    );
    let database = world.db.open("engine", kit_testdb::LIMITS);
    let core = Core {
        cell,
        country: pricing_limits::Code::parse(&pack.country).unwrap(),
        currency: money(0).currency(),
        zone: BusinessZone::parse("America/La_Paz").unwrap(),
        closing: ClosingTime::parse("00:00").unwrap(),
    };
    let outside = Outside {
        configuration: Arc::new(Current(reader)),
        screening: if real {
            Arc::new(Risk(Some(asking)))
        } else {
            Arc::new(Allows)
        },
        ends: Arc::new(NothingEnded),
        pins: Arc::new(NoPin),
        guard: Arc::new(NoGuard),
        stops: Arc::new(NoStops),
        chain_key: Arc::new(Seal::read(&folder.join("keys/chain")).unwrap()),
    };
    let random = Arc::new(SystemRandom);
    let (engine, ledger) = compose(core, database.clone(), clock, random, outside);
    (database, engine, ledger)
}

fn base64(text: &str) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let mut bytes = [0_u8; 3];
        bytes[..chunk.len()].copy_from_slice(chunk);
        let all = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for at in 0..4 {
            let sign = SIGNS[((all >> (18 - 6 * at)) & 63) as usize];
            out.push(if at <= chunk.len() { sign as char } else { '=' });
        }
    }
    out
}

impl Bench<'_> {
    fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    fn next(&self) -> UuidText {
        key(self.keys.fetch_add(1, Ordering::SeqCst))
    }

    async fn person(&self, units: i64) -> Person {
        let party = PartyId::new(&SystemClock, &SystemRandom);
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
        &self,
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
        };
        let admitted = self.admitted::<op::Quote>(from, None, self.next());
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
        let admitted = self.admitted::<op::Submit>(who, Some((&hash, &act)), of_key);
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
        let (database, engine, ledger) = engine(world, false).await;
        let wallets = Wallets::new(
            ledger.clone(),
            Arc::new(SystemClock),
            Arc::new(SystemRandom),
            Arc::new(wallets::Settings::new(vec![money(0).currency()])),
            Arc::new(Silent),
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
        for of_account in ["4000", "2500", "1000"] {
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
            bank: opened[2],
            keys: AtomicU32::new(1),
        }
    }
}

pub async fn movements(world: &mut World) {
    let risk = world.start_risk();
    let bench = Bench::start(world).await;
    let (payer, payee) = (bench.person(100_000).await, bench.person(0).await);

    // From quote to completed: amount, fee and tax are lines of their own.
    let quote = bench.quote(&payer, &payee, 10_000).await.unwrap();
    let first = bench.next();
    let done = bench.submit(&payer, &quote, first.clone()).await.unwrap();
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(bench.available(&payee).await, 10_000);
    assert_eq!(bench.available(&payer).await, 100_000 - 10_000 - 500 - 60);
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
    let (database, engine_again, _) = engine(world, false).await;
    let mut context = kit_testdb::context(&database, "movement");
    let later = SystemClock.now().unix_millis() + 60_000;
    engine_again.resume(&mut context, later, 10).await.unwrap();
    let repeated = bench.submit(&payer, &stopped, of_stop).await.unwrap();
    assert_eq!(repeated.state, MovementState::Completed);
    assert_eq!(bench.available(&payee).await, before + 3_000);

    // The real `risk`, which gives no allowing answer here, and then away: refused, nothing
    // booked.
    let (_, through_risk, _) = engine(world, true).await;
    let mut bench = bench;
    bench.engine = through_risk;
    let held = bench.available(&payer).await;
    let lines = world.db.ask("SELECT count(*) FROM ledger.line");
    let mut risk = Some(risk);
    for units in [4_000, 4_001] {
        let asked = bench.quote(&payer, &payee, units).await.unwrap();
        let answer = bench.submit(&payer, &asked, bench.next()).await;
        assert!(!answer.is_ok_and(|m| m.state == MovementState::Completed));
        drop(risk.take());
    }
    assert_eq!(bench.available(&payer).await, held);
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.line"), lines);
}
