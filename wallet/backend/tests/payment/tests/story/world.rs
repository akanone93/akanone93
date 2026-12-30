// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Everything of one cell: the database with all modules, the PIN service beside it and the
//! program that joins them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use configuration::values::Pack;
use configuration::{MIGRATIONS as CONFIGURATION, Reader};
use identity::{Secrets, Settings, SignIn, Trust};
use kit_contract::{Code, PersonalText, Refused, UuidText};
use kit_db::{Cause, Context, Database, Limits, Work};
use kit_errors::GeneralError;
use kit_ids::{
    BusinessZone, CellId, Clock, ClosingTime, Instant, LedgerAccountId, PartyId, SystemClock,
    SystemRandom,
};
use kit_money::Currency;
use kit_testdb::TestDb;
use ledger::{Chart, Ledger};
use movement::{Ends, EndsPage, Engine, NoAnswer, Parts, PinCheck, SealedPin};
use parties::Parties;
use parties::keys::LocalKeys;
use payment::{PinDesk, Receivers, ReceiversParts, SignInEnds, SignInPins, Tariffs};
use pricing_limits as pricing;
use proofs::{Algorithm, Env, PinProof, Release};
use wallets::{NativeProvider, NativeWallets, Wallets};

use crate::keys::{PROOF_KEY, TestKeys, public_of, signer};
use crate::outside::{Around, Silent, Taking};
use crate::pinside::{CELL, PinSide, SERVICE, w};

pub(crate) type Desk = PinDesk<TestKeys, crate::pinside::Reports, wallet_pin::Machine>;
pub(crate) type Identity = SignIn<Desk, Around>;

pub(crate) const FEE: i64 = 500;
pub(crate) const RELEASE: [u8; 32] = [0x11; 32];
pub(crate) const LINES: [u8; 32] = [0x22; 32];
const QUOTE_LIFETIME_MS: i64 = 120_000;
const PACK: &str = r#"{"packVersion":"t.1","groups":{"limits":[
 {"key":"limits.level1.dayMax","unit":"count","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-12-01","value":"50000","direction":"max"}]}}"#;

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn etb() -> Currency {
    Currency::parse("ETB").unwrap()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// Until when a request of the test may run.
pub(crate) fn deadline() -> Instant {
    let now = SystemClock.now().unix_millis();
    Instant::from_unix_millis(now + 60_000).unwrap()
}

/// The clock of the engine: the present, and as many days ahead as a story has let pass.
#[derive(Default)]
pub(crate) struct Ahead(pub(crate) AtomicU32);

impl Clock for Ahead {
    fn now(&self) -> Instant {
        let days = i64::from(self.0.load(Ordering::SeqCst));
        let now = SystemClock.now().unix_millis();
        Instant::from_unix_millis(now + days * 86_400_000).unwrap()
    }
}

fn zone() -> BusinessZone {
    BusinessZone::parse("Africa/Addis_Ababa").unwrap()
}

fn closing() -> ClosingTime {
    ClosingTime::parse("00:00").unwrap()
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    core: Core,
    pub(crate) identity: Arc<Identity>,
    pub(crate) receivers: Arc<Receivers>,
    pub(crate) engine: Engine,
    /// Accounts of fees, tax and the bank.
    pub(crate) accounts: [LedgerAccountId; 3],
    numbers: AtomicU32,
}

impl std::ops::Deref for World {
    type Target = Core;

    fn deref(&self) -> &Core {
        &self.core
    }
}

/// The PIN check of the engine; the test lets the program end right after it.
struct Dying {
    inner: SignInPins<Desk, Around>,
    die: Arc<AtomicBool>,
}

impl PinCheck for Dying {
    fn check<'a>(&'a self, sealed: SealedPin<'a>) -> Work<'a, (), Refused> {
        Box::pin(async move {
            self.inner.check(sealed).await?;
            if self.die.swap(false, Ordering::SeqCst) {
                return Err(Refused::from(GeneralError::NotAllowed));
            }
            Ok(())
        })
    }
}

fn open(db: &TestDb, part: &str) -> Database {
    let limits = Limits {
        connections: 12,
        statement: Duration::from_secs(20),
        lock_wait: Duration::from_secs(10),
    };
    db.open(part, limits)
}

fn sign_in(around: Around, pin: &PinSide) -> Identity {
    let known = proofs::Key::new::<PinProof>(
        w(PROOF_KEY),
        Algorithm::Es256,
        w(SERVICE),
        w(CELL),
        Env::Test,
        &pin.keys.0.proof_public,
    );
    let trust = Trust {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        pin_issuer: SERVICE.to_owned(),
        audience: "identity".to_owned(),
        pin_keys: proofs::Keys::new(vec![known.unwrap()]).unwrap(),
        releases: vec![Release {
            digest: w(&hex(&RELEASE)),
            languages: vec![w("en")],
        }],
        watch_key: public_of(&signer()).to_vec(),
        web: None,
        gateway: None,
        bank: None,
    };
    SignIn::new(
        (PinDesk::new(pin.service.clone()), around),
        Secrets::new(&[1; 32], &[2; 32]).unwrap(),
        trust,
        Settings::default(),
        (Arc::new(SystemClock), Arc::new(SystemRandom)),
    )
}

/// Enters the key that signs the tokens of sessions and tells it in a list, as `identity` does.
async fn list_token_key(db: &TestDb, database: &Database) {
    let mut context = kit_testdb::context(database, "stf_1");
    let none = kit_flow::Boundaries::default();
    let public = crate::phone::Key::new().public();
    let added = identity::add_token_key(&mut context, &none, "token-1", &public).await;
    added.unwrap();
    let home = kit_request::Home {
        cell: kit_ids::CellId::parse(CELL).unwrap(),
        env: proofs::Env::Test,
        part: kit_request::Part::home(kit_contract::Module::Identity).unwrap(),
    };
    let lists = crate::phone::Key::new();
    let sign = |bytes: &[u8]| Some(lists.sign(bytes));
    let listed = identity::publish_list(&mut context, &none, home, &sign).await;
    assert_eq!(listed.unwrap(), Some(1));
    // The key has been known for longer than identity.keyOverlap (`IDN-051`).
    let _ = db.ask(
        "ALTER TABLE identity.token_key DISABLE TRIGGER USER; \
         UPDATE identity.token_key SET listed_at = listed_at - interval '8 days'; \
         ALTER TABLE identity.token_key ENABLE TRIGGER USER; \
         ALTER TABLE identity.token_key ENABLE ALWAYS TRIGGER guard",
    );
}

fn parties(clock: Arc<SystemClock>, random: Arc<SystemRandom>) -> Parties {
    let keys = LocalKeys::new(
        BTreeMap::from([(1, zeroize::Zeroizing::new([3; 32]))]),
        clock.clone(),
        random.clone(),
        10_000,
        10_000,
    );
    let settings = parties::Settings::default();
    let events = Arc::new(Silent);
    Parties::new(clock, random, Arc::new(keys), &[42; 32], settings, events)
}

async fn accounts(ledger: &Ledger, ctx: &mut Context) -> [LedgerAccountId; 3] {
    let now = SystemClock.now();
    let today = zone().business_date(now, closing()).unwrap();
    let after = Instant::from_unix_millis(now.unix_millis() + 86_400_000).unwrap();
    let tomorrow = zone().business_date(after, closing()).unwrap();
    for day in [today, tomorrow] {
        while ctx
            .transaction(Cause::operation("ledger.TurnDay"), async |tx| {
                ledger.turn_day(tx, day).await
            })
            .await
            .unwrap()
            .is_some()
        {}
    }
    let mut opened = Vec::new();
    for of_account in ["4000", "2500.service", "1000"] {
        let request = ledger::OpenAccountRequest {
            code: code(of_account),
            currency: etb(),
            owner_ref: None,
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        let account = ctx
            .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                ledger.open_account(tx, &request).await
            })
            .await
            .unwrap();
        opened.push(account.account.id);
    }
    opened.try_into().unwrap()
}

/// What a program is made of; a program that is started again gets the same.
pub(crate) struct Core {
    pub(crate) cell: CellId,
    pub(crate) parties: Parties,
    pub(crate) wallets: Wallets,
    pub(crate) pin: Arc<PinSide>,
    pub(crate) sent: Arc<Mutex<Vec<String>>>,
    pub(crate) faces: Arc<Mutex<BTreeMap<String, (PartyId, Vec<u8>)>>>,
    pub(crate) identity_db: Database,
    pub(crate) people_db: Database,
    pub(crate) engine_db: Database,
    facts_db: Database,
    configuration: Arc<Reader>,
    die_after_pin: Arc<AtomicBool>,
    pub(crate) deaf: Arc<AtomicBool>,
    pub(crate) ahead: Arc<Ahead>,
}

/// The program that joins the modules. It keeps nothing that a new one would lack.
fn program(core: &Core) -> (Arc<Identity>, Arc<Receivers>, Engine) {
    let clock = Arc::clone(&core.ahead);
    let random = Arc::new(SystemRandom);
    let around = Around {
        parties: core.parties.clone(),
        people: core.people_db.clone(),
        pin: core.pin.clone(),
        sent: Arc::clone(&core.sent),
        faces: Arc::clone(&core.faces),
    };
    let identity = Arc::new(sign_in(around, &core.pin));
    let receivers = Arc::new(Receivers::new(ReceiversParts {
        parties: core.parties.clone(),
        people: core.people_db.clone(),
        wallets: NativeWallets::new(core.wallets.clone()),
        engine: core.facts_db.clone(),
        cell: core.cell,
        home: pricing::Code::parse("XT").unwrap(),
        deadline: Arc::new(deadline),
    }));
    let pins = SignInPins::new(
        identity.clone(),
        core.identity_db.clone(),
        Arc::new(deadline),
    );
    let engine = Engine::new(Parts {
        wallets: core.wallets.clone(),
        provider: NativeProvider::new(core.wallets.clone(), core.engine_db.clone()),
        cell: core.cell,
        zone: zone(),
        closing: closing(),
        pricing: pricing::PricingLimits::new(clock.clone()),
        configuration: core.configuration.clone(),
        directory: receivers.clone(),
        screening: Arc::new(Silent),
        pins: Arc::new(Dying {
            inner: pins,
            die: core.die_after_pin.clone(),
        }),
        guard: Arc::new(Taking),
        ends: Arc::new(Deafened {
            inner: SignInEnds::new(
                identity.clone(),
                core.identity_db.clone(),
                core.cell,
                Arc::new(deadline),
            ),
            deaf: core.deaf.clone(),
        }),
        clock,
        random,
    });
    (identity, receivers, engine)
}

/// The stream of ends, which the test can silence.
struct Deafened {
    inner: SignInEnds<Desk, Around>,
    deaf: Arc<AtomicBool>,
}

impl Ends for Deafened {
    fn since<'a>(&'a self, after: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        if self.deaf.load(Ordering::SeqCst) {
            return Box::pin(async { Err(NoAnswer) });
        }
        self.inner.since(after)
    }
}

impl World {
    /// A cell that serves, with this daily limit of a sender.
    pub(crate) async fn new(daily: i64) -> Self {
        let migrations = [
            ledger::MIGRATIONS,
            pricing_limits::MIGRATIONS,
            wallets::MIGRATIONS,
            movement::MIGRATIONS,
            identity::MIGRATIONS,
            parties::MIGRATIONS,
            CONFIGURATION,
        ]
        .concat();
        let db = TestDb::new(&migrations).await;
        let pin = Arc::new(PinSide::new(&db).await);
        let engine_db = open(&db, "engine");
        let clock = Arc::new(SystemClock);
        let random = Arc::new(SystemRandom);
        let chart = ledger::Settings::new(Chart::standard(), zone(), closing());
        let chart = Arc::new(Arc::new(chart));
        let ledger = Ledger::new(clock.clone(), random.clone(), chart, Arc::new(Silent));
        let wallets = Wallets::new(
            ledger.clone(),
            clock.clone(),
            random.clone(),
            Arc::new(wallets::Settings::new(vec![etb()])),
            Arc::new(Silent),
            Arc::new(Silent),
        )
        .with_levels(Arc::new(wallets::CellLevel::Normal));
        let parties = parties(clock, random);
        crate::release::activate(&db);
        let tariffs = Tariffs {
            currency: etb(),
            home: "XT",
            zone: "<+03>-3",
            fee: FEE,
            tax_ppm: 150_000,
            daily,
            largest: 1_000_000_000,
            quote_lifetime_ms: QUOTE_LIFETIME_MS,
            duplicate_window_ms: 600_000,
            increase_notice_days: 45,
            raise_delay_hours: 24,
        };
        let mut staff = payment::context(&open(&db, "staff"), "stf_1").unwrap();
        let pack = Pack::read(PACK.as_bytes()).unwrap();
        let reader = Reader::start(
            &mut staff,
            pack,
            Arc::new(tariffs),
            Arc::new(SystemClock),
            crate::release::trust(),
        );
        let configuration = Arc::new(reader.await.unwrap());
        let mut money = payment::context(&engine_db, "movement").unwrap();
        let accounts = accounts(&ledger, &mut money).await;
        let core = Core {
            cell: CellId::parse(CELL).unwrap(),
            parties,
            wallets,
            pin,
            sent: Arc::default(),
            faces: Arc::default(),
            identity_db: open(&db, "identity"),
            people_db: open(&db, "people"),
            facts_db: open(&db, "engine"),
            engine_db,
            configuration,
            die_after_pin: Arc::default(),
            deaf: Arc::default(),
            ahead: Arc::default(),
        };
        list_token_key(&db, &core.identity_db).await;
        let (identity, receivers, engine) = program(&core);
        Self {
            db,
            core,
            identity,
            receivers,
            engine,
            accounts,
            numbers: AtomicU32::new(1),
        }
    }

    /// The program ends and a new one starts over the same databases.
    pub(crate) fn restart(&mut self) {
        (self.identity, self.receivers, self.engine) = program(&self.core);
    }

    /// The next time the engine has a PIN checked, the program ends right after the check.
    pub(crate) fn die_after_pin(&self) {
        self.core.die_after_pin.store(true, Ordering::SeqCst);
    }

    pub(crate) fn next(&self) -> u32 {
        self.numbers.fetch_add(1, Ordering::SeqCst)
    }

    pub(crate) fn key(&self) -> UuidText {
        UuidText::parse(&format!("0192f0c1-0000-4000-8000-{:012}", self.next())).unwrap()
    }

    #[expect(
        clippy::unused_self,
        reason = "every other helper is asked of the world"
    )]
    pub(crate) fn context(&self, database: &Database, principal: &str) -> Context {
        // The time of a minute: 200 payments may wait for one another in a test build.
        kit_testdb::context(database, principal)
    }

    /// The number of rows that a question of the test counts.
    pub(crate) fn count(&self, of: &str) -> i64 {
        self.db
            .ask(&format!("SELECT count(*) FROM {of}"))
            .parse()
            .unwrap()
    }

    pub(crate) fn personal(text: &str) -> PersonalText {
        PersonalText::new(text.to_owned())
    }
}
