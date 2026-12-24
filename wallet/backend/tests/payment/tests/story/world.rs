// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Everything of one cell: the database with all modules, the PIN service beside it and the
//! program that joins them.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use configuration::values::Pack;
use configuration::{MIGRATIONS as CONFIGURATION, Reader};
use identity::{Secrets, Settings, SignIn, Trust};
use kit_contract::{Code, PersonalText, UuidText};
use kit_db::{Cause, Context, Database, Limits};
use kit_ids::{
    BusinessZone, CellId, Clock, ClosingTime, Instant, LedgerAccountId, PartyId, SystemClock,
    SystemRandom,
};
use kit_money::Currency;
use kit_testdb::TestDb;
use ledger::{Chart, Ledger};
use movement::{Engine, Parts};
use parties::Parties;
use parties::keys::LocalKeys;
use payment::{Levels, PinDesk, Receivers, ReceiversParts, SignInPins, Tariffs};
use pricing_limits as pricing;
use proofs::{Algorithm, Env, PinProof, Release};
use wallets::{NativeProvider, NativeWallets, Wallets};

use crate::keys::{PROOF_KEY, TestKeys, public_of, signer};
use crate::outside::{Around, Silent};
use crate::pinside::{CELL, PinSide, SERVICE, w};

pub(crate) type Desk = PinDesk<TestKeys, crate::pinside::Reports, wallet_pin::Machine>;
pub(crate) type Identity = SignIn<Desk, Around>;

pub(crate) const FEE: i64 = 500;
pub(crate) const RELEASE: [u8; 32] = [0x11; 32];
pub(crate) const LINES: [u8; 32] = [0x22; 32];
const PACK: &str = r#"{"packVersion":"t.1","groups":{"limits":[
 {"key":"limits.level1.dayMax","unit":"count","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-12-01","value":"50000","direction":"max"}]}}"#;

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn etb() -> Currency {
    Currency::parse("ETB").unwrap()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Until when a request of the test may run.
pub(crate) fn deadline() -> Instant {
    let now = SystemClock.now().unix_millis();
    Instant::from_unix_millis(now + 30_000).unwrap()
}

fn zone() -> BusinessZone {
    BusinessZone::parse("Africa/Addis_Ababa").unwrap()
}

fn closing() -> ClosingTime {
    ClosingTime::parse("00:00").unwrap()
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) cell: CellId,
    pub(crate) identity_db: Database,
    pub(crate) people_db: Database,
    pub(crate) engine_db: Database,
    pub(crate) identity: Arc<Identity>,
    pub(crate) parties: Parties,
    levels: Arc<Levels>,
    pub(crate) wallets: Wallets,
    pub(crate) ledger: Ledger,
    pub(crate) pin: Arc<PinSide>,
    pub(crate) sent: Arc<Mutex<Vec<String>>>,
    pub(crate) faces: Arc<Mutex<BTreeMap<String, (PartyId, Vec<u8>)>>>,
    pub(crate) receivers: Arc<Receivers>,
    pub(crate) engine: Engine,
    configuration: Arc<Reader>,
    /// Accounts of fees, tax and the bank.
    pub(crate) accounts: [LedgerAccountId; 3],
    numbers: AtomicU32,
}

fn open(db: &TestDb, part: &str) -> Database {
    let limits = Limits {
        connections: 12,
        statement: Duration::from_secs(20),
        lock_wait: Duration::from_secs(10),
    };
    db.open(part, limits)
}

/// A release with the institution, approved by two persons and active, written as the
/// configuration tests write it: approval and activation have no operation here.
fn release(db: &TestDb) {
    let cause = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
        '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let author = "stf_00000000000000000000000009";
    let id = "'00000000-0000-7000-8000-000000000001'";
    let institution = r#"{"legalName":"A","languages":["en"]}"#;
    let mut all = vec![
        "INSERT INTO config.cell (institution, environment) \
         VALUES ('ins_00000000000000000000000001', 'test')"
            .to_owned(),
        format!(
            "INSERT INTO config.release (id, title, reason, created_by) \
             VALUES ({id}, 'first', 'r', '{author}')"
        ),
        format!(
            "INSERT INTO config.document_version (id, release_id, kind, name, schema_version, \
             content, created_by, reason) VALUES (gen_random_uuid(), {id}, 'institution', \
             'default', 1, convert_to('{institution}', 'UTF8'), '{author}', 'r')"
        ),
        format!("UPDATE config.release SET state = 'checked' WHERE id = {id}"),
    ];
    for signer in [1, 2] {
        all.push(format!(
            "INSERT INTO config.approval (release_id, digest, signer) SELECT id, \
             config.digest(id), 'stf_{signer:026}' FROM config.release WHERE id = {id}"
        ));
    }
    for state in ["approved", "scheduled", "active"] {
        all.push(format!(
            "UPDATE config.release SET state = '{state}', effective_at = now() WHERE id = {id}"
        ));
    }
    for statement in all {
        db.psql("postgres", &["BEGIN", cause, &statement, "COMMIT"])
            .unwrap();
    }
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
    };
    SignIn::new(
        (PinDesk::new(pin.service.clone()), around),
        Secrets::new(&[1; 32], &[2; 32]).unwrap(),
        trust,
        Settings::default(),
        (Arc::new(SystemClock), Arc::new(SystemRandom)),
    )
}

fn parties(levels: Arc<Levels>, clock: Arc<SystemClock>, random: Arc<SystemRandom>) -> Parties {
    let keys = LocalKeys::new(
        BTreeMap::from([(1, zeroize::Zeroizing::new([3; 32]))]),
        clock.clone(),
        random.clone(),
        10_000,
        10_000,
    );
    let settings = parties::Settings::default();
    Parties::new(clock, random, Arc::new(keys), &[42; 32], settings, levels)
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
    for of_account in ["4000", "2500", "1000"] {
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

/// The program that joins the modules: started again, it remembers no receiver.
fn program(world: &Built) -> (Arc<Receivers>, Engine) {
    let clock = Arc::new(SystemClock);
    let random = Arc::new(SystemRandom);
    let receivers = Arc::new(Receivers::new(ReceiversParts {
        parties: world.parties.clone(),
        levels: world.levels.clone(),
        people: world.people_db.clone(),
        wallets: NativeWallets::new(world.wallets.clone()),
        engine: world.engine_db.clone(),
        cell: CellId::parse(CELL).unwrap(),
        home: pricing::Code::parse("XT").unwrap(),
        deadline: Arc::new(deadline),
    }));
    let pins = SignInPins::new(
        world.identity.clone(),
        world.identity_db.clone(),
        Arc::new(deadline),
    );
    let engine = Engine::new(Parts {
        wallets: world.wallets.clone(),
        provider: NativeProvider::new(world.wallets.clone(), world.engine_db.clone()),
        cell: CellId::parse(CELL).unwrap(),
        zone: zone(),
        closing: closing(),
        pricing: pricing::PricingLimits::new(clock.clone()),
        configuration: world.configuration.clone(),
        directory: receivers.clone(),
        screening: Arc::new(Silent),
        pins: Arc::new(pins),
        guard: Arc::new(Silent),
        clock,
        random,
    });
    (receivers, engine)
}

/// What a program is made of.
struct Built<'a> {
    parties: &'a Parties,
    levels: &'a Arc<Levels>,
    wallets: &'a Wallets,
    people_db: &'a Database,
    engine_db: &'a Database,
    identity_db: &'a Database,
    identity: &'a Arc<Identity>,
    configuration: &'a Arc<Reader>,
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
        let identity_db = open(&db, "identity");
        let people_db = open(&db, "people");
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
        );
        let levels = Arc::new(Levels::default());
        let parties = parties(levels.clone(), clock, random);
        let (sent, faces) = (Arc::default(), Arc::default());
        let around = Around {
            parties: parties.clone(),
            people: people_db.clone(),
            pin: pin.clone(),
            sent: Arc::clone(&sent),
            faces: Arc::clone(&faces),
        };
        let identity = Arc::new(sign_in(around, &pin));
        release(&db);
        let tariffs = Tariffs {
            currency: etb(),
            home: "XT",
            zone: "<+03>-3",
            fee: FEE,
            tax_ppm: 150_000,
            daily,
            quote_lifetime_ms: 120_000,
        };
        let mut staff = payment::context(&open(&db, "staff"), "stf_1").unwrap();
        let pack = Pack::read(PACK.as_bytes()).unwrap();
        let reader = Reader::start(&mut staff, pack, Arc::new(tariffs));
        let configuration = Arc::new(reader.await.unwrap());
        let mut money = payment::context(&engine_db, "movement").unwrap();
        let accounts = accounts(&ledger, &mut money).await;
        let (receivers, engine) = program(&Built {
            parties: &parties,
            levels: &levels,
            wallets: &wallets,
            people_db: &people_db,
            engine_db: &engine_db,
            identity_db: &identity_db,
            identity: &identity,
            configuration: &configuration,
        });
        Self {
            db,
            cell: CellId::parse(CELL).unwrap(),
            identity_db,
            people_db,
            engine_db,
            identity,
            parties,
            levels,
            wallets,
            ledger,
            pin,
            sent,
            faces,
            receivers,
            engine,
            configuration,
            accounts,
            numbers: AtomicU32::new(1),
        }
    }

    /// A new program over the same databases.
    pub(crate) fn restart(&mut self) {
        (self.receivers, self.engine) = program(&Built {
            parties: &self.parties,
            levels: &self.levels,
            wallets: &self.wallets,
            people_db: &self.people_db,
            engine_db: &self.engine_db,
            identity_db: &self.identity_db,
            identity: &self.identity,
            configuration: &self.configuration,
        });
    }

    pub(crate) fn next(&self) -> u32 {
        self.numbers.fetch_add(1, Ordering::SeqCst)
    }

    pub(crate) fn key(&self) -> UuidText {
        UuidText::parse(&format!("0192f0c1-0000-4000-8000-{:012}", self.next())).unwrap()
    }

    pub(crate) fn context(&self, database: &Database, principal: &str) -> Context {
        payment::context(database, principal).unwrap()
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
