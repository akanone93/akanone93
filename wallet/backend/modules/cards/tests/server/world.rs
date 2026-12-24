// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The parts that the module does not own, as the tests need them, and a database of its own.

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cards::ports::{
    Alerts, CardProcessor, Configuration, Funding, Issue, Issued, Later, Movements, NoMoney,
    Parties, Payment, Person, ProcessorControls, Product, Products, Proof, Reserved, Said, Session,
    Settings,
};
use cards::{CardModule, OPERATIONS, Parts};
use kit_contract::testing::Ask;
use kit_contract::{Approval, Body, Caller, Halted, UuidText};
use kit_db::Context;
use kit_ids::{CardId, Clock, FixedClock, Instant, PartyId, SeededRandom};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use serde_json::{Value, json};

use crate::suite::dispatch;

pub(crate) const PERSON: &str = "pty_01jv000000e00800000000000a";
pub(crate) const OTHER: &str = "pty_01jv000000e00800000000000g";
pub(crate) const WALLET: &str = "wal_01m8qedc00e008000000000001";
/// A wallet in a currency with three decimals.
pub(crate) const FINE_WALLET: &str = "wal_01m8qedc00e008000000000003";
pub(crate) const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";
pub(crate) const NOW: i64 = 1_796_116_504_120;
/// 2026-12-01T09:00:00.000Z, when the seeded cards began.
pub(crate) const BEGAN: i64 = 1_796_115_600_000;

pub(crate) fn card(n: u32) -> String {
    format!("crd_01m8qedc00e00800000000000{n}")
}

/// What the parts outside do and have seen.
#[derive(Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a switch of one test"
)]
pub(crate) struct Outside {
    pub(crate) down: bool,
    pub(crate) silent_money: bool,
    /// Why movement does not reserve, whatever the balance.
    pub(crate) no_money: Option<NoMoney>,
    pub(crate) session_ended: bool,
    pub(crate) pay_delay: Duration,
    pub(crate) issued: Vec<String>,
    pub(crate) states: Vec<(String, String)>,
    pub(crate) controls: Vec<ProcessorControls>,
    pub(crate) balance: BTreeMap<String, i64>,
    /// Key to wallet, movement and amount.
    pub(crate) holds: BTreeMap<String, (String, String, i64)>,
    pub(crate) released: Vec<(String, i64)>,
    pub(crate) fees: Vec<String>,
    pub(crate) alerts: Vec<String>,
    pub(crate) max_cards: Option<i64>,
    pub(crate) paid_product: bool,
    /// What the processor gives as the reference of a new card, if not its own.
    pub(crate) card_ref: Option<String>,
    pub(crate) child: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Fakes(pub(crate) Arc<Mutex<Outside>>);

impl Fakes {
    pub(crate) fn get(&self) -> MutexGuard<'_, Outside> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn said<T>(&self, value: T) -> Said<T> {
        if self.get().down {
            Said::Unconfirmed
        } else {
            Said::Done(value)
        }
    }
}

fn letter(c: char) -> char {
    c.to_digit(10)
        .map_or(c, |d| char::from(b'A' + u8::try_from(d).unwrap()))
}

fn ready<'a, T: Send + 'a>(value: T) -> Later<'a, T> {
    Box::pin(core::future::ready(value))
}

impl CardProcessor for Fakes {
    fn issue<'a>(&'a self, order: &'a Issue) -> Later<'a, Said<Issued>> {
        let key = order.key.to_string();
        self.get().issued.push(key.clone());
        let given = self.get().card_ref.clone();
        ready(self.said(Issued {
            connector: "sample".to_owned(),
            // The same key gives the same card.
            card_ref: given.unwrap_or_else(|| key.chars().map(letter).collect()),
            last_four: "0001".to_owned(),
            expiry_month: "2029-12".to_owned(),
            scheme: "sample".to_owned(),
        }))
    }

    fn activate<'a>(&'a self, _: &'a str, _: &'a Proof) -> Later<'a, Said<()>> {
        ready(self.said(()))
    }

    fn set_state<'a>(&'a self, card: &'a str, state: &'a str, _: &'a str) -> Later<'a, Said<()>> {
        if !self.get().down {
            self.get().states.push((card.to_owned(), state.to_owned()));
        }
        ready(self.said(()))
    }

    fn set_controls<'a>(&'a self, _: &'a str, c: &'a ProcessorControls) -> Later<'a, Said<()>> {
        if !self.get().down {
            self.get().controls.push(c.clone());
        }
        ready(self.said(()))
    }

    fn start_session<'a>(
        &'a self,
        _: &'a str,
        _: bool,
        life: Duration,
    ) -> Later<'a, Said<Session>> {
        let millis = i64::try_from(life.as_millis()).unwrap();
        let end = if self.get().session_ended {
            NOW - 1_000
        } else {
            NOW + millis
        };
        ready(self.said(Session {
            token: "session-1".to_owned(),
            expires_at: Instant::from_unix_millis(end).unwrap(),
        }))
    }
}

impl Parties for Fakes {
    fn person(&self, party: PartyId) -> Later<'_, Option<Person>> {
        let child = self.get().child && party.to_string() == OTHER;
        ready(Some(Person {
            level: 2,
            name: "Ada Example".to_owned(),
            latin_name: None,
            child,
        }))
    }

    fn is_guardian(&self, guardian: PartyId, child: PartyId) -> Later<'_, bool> {
        let right = self.get().child && guardian.to_string() == PERSON;
        ready(right && child.to_string() == OTHER)
    }

    fn verified_address<'a>(&'a self, _: PartyId, address: &'a str) -> Later<'a, bool> {
        ready(address == "home" || address == "office")
    }

    fn branch<'a>(&'a self, code: &'a str) -> Later<'a, bool> {
        ready(code == "central")
    }
}

impl Products for Fakes {
    fn all(&self) -> Vec<Product> {
        let classic = Product {
            code: "classic".to_owned(),
            kind: "wallet".to_owned(),
            forms: ["physical", "virtual", "single_use"]
                .map(str::to_owned)
                .to_vec(),
            min_level: 1,
            fee: self.get().paid_product.then(|| money("XAF", 500)),
            maximum: [Some(100_000), Some(200_000), Some(500_000)],
            switches: [true, false, true, true, false],
            blocked_categories: vec!["gambling".to_owned()],
            renews: true,
        };
        let debit = Product {
            code: "debit".to_owned(),
            kind: "debit".to_owned(),
            ..classic.clone()
        };
        vec![classic, debit]
    }

    fn funding<'a>(&'a self, reference: &'a str) -> Later<'a, Option<Funding>> {
        let (owner, currency) = match reference {
            WALLET => (PERSON, "XAF"),
            FINE_WALLET => (PERSON, "KWD"),
            "wal_01m8qedc00e008000000000002" => (OTHER, "XAF"),
            _ => return ready(None),
        };
        ready(Some(Funding {
            owner: PartyId::parse(owner).unwrap(),
            currency: Currency::parse(currency).unwrap(),
        }))
    }
}

pub(crate) fn money(currency: &str, minor: i64) -> Money {
    Money::new(Currency::parse(currency).unwrap(), minor)
}

impl Movements for Fakes {
    fn pay<'a>(&'a self, payment: &'a Payment) -> Later<'a, Reserved> {
        Box::pin(async move {
            let delay = self.get().pay_delay;
            let reserved = {
                let mut out = self.get();
                let wallet = payment.funding.clone();
                let held: i64 = out
                    .holds
                    .values()
                    .filter(|h| h.0 == wallet)
                    .map(|h| h.2)
                    .sum();
                let amount = payment.amount.minor_units();
                if out.silent_money {
                    Reserved::Unconfirmed
                } else if let Some(why) = out.no_money {
                    Reserved::Refused(why)
                } else if out.balance.get(&wallet).copied().unwrap_or(0) - held < amount {
                    Reserved::Refused(NoMoney::Funds)
                } else {
                    let movement = MOVEMENT.to_owned();
                    out.holds
                        .insert(payment.key.clone(), (wallet, movement.clone(), amount));
                    Reserved::Held(movement)
                }
            };
            // The money is reserved before the answer is on its way.
            tokio::time::sleep(delay).await;
            reserved
        })
    }

    fn void<'a>(&'a self, key: &'a str) -> Later<'a, bool> {
        let mut out = self.get();
        let done = !out.down;
        if done {
            out.holds.remove(key);
        }
        ready(done)
    }

    fn release<'a>(&'a self, _: &'a str, amount: Money, key: &'a str) -> Later<'a, bool> {
        self.get()
            .released
            .push((key.to_owned(), amount.minor_units()));
        ready(true)
    }

    fn reserve_fee<'a>(&'a self, card: CardId, _: &'a str, _: Money) -> Later<'a, bool> {
        self.get().fees.push(format!("reserve {card}"));
        ready(!self.get().silent_money)
    }

    fn book_fee(&self, card: CardId) -> Later<'_, bool> {
        self.get().fees.push(format!("book {card}"));
        ready(true)
    }

    fn release_fee(&self, card: CardId) -> Later<'_, bool> {
        self.get().fees.push(format!("release {card}"));
        ready(true)
    }
}

impl Alerts for Fakes {
    fn raise(&self, code: &'static str, _: &str) {
        self.get().alerts.push(code.to_owned());
    }
}

impl Configuration for Fakes {
    fn settings(&self) -> Settings {
        let mut settings = Settings::defaults("XA");
        if let Some(most) = self.get().max_cards {
            settings.max_per_person = most;
        }
        settings
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) outside: Fakes,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) module: CardModule,
    keys: AtomicU32,
}

impl World {
    /// A database without cards.
    pub(crate) async fn empty() -> Self {
        let db = TestDb::new(cards::MIGRATIONS).await;
        let outside = Fakes::default();
        outside.get().balance.insert(WALLET.to_owned(), 10_000);
        outside.get().balance.insert(FINE_WALLET.to_owned(), 10_000);
        let clock = Arc::new(FixedClock::new(Instant::from_unix_millis(NOW).unwrap()));
        let shared: Arc<dyn Clock> = Arc::<FixedClock>::clone(&clock);
        let parts = Parts {
            processor: Arc::new(outside.clone()),
            parties: Arc::new(outside.clone()),
            products: Arc::new(outside.clone()),
            money: Arc::new(outside.clone()),
            alerts: Arc::new(outside.clone()),
            configuration: Arc::new(outside.clone()),
            clock: shared,
            random: Arc::new(SeededRandom::new(1)),
        };
        let module = CardModule::new(parts);
        let keys = AtomicU32::new(1);
        Self {
            db,
            outside,
            clock,
            module,
            keys,
        }
    }

    /// The cards of the samples: 1 active, 2 of somebody else, 3 sent, 4 frozen, 5 blocked,
    /// 6 producing, 7 sent and locked, 8 reported lost; one held authorisation on card 1.
    pub(crate) async fn seeded() -> Self {
        let world = Self::empty().await;
        let states = [
            (1, PERSON, "active", "NULL", "NULL", 0),
            (2, OTHER, "active", "NULL", "NULL", 0),
            (3, PERSON, "sent", "NULL", "NULL", 0),
            (
                4,
                PERSON,
                "frozen",
                "NULL",
                "'pty_01jv000000e00800000000000a'",
                0,
            ),
            (5, PERSON, "blocked", "'risk'", "NULL", 0),
            (6, PERSON, "producing", "NULL", "NULL", 0),
            (7, PERSON, "sent", "NULL", "NULL", 3),
            (8, PERSON, "blocked", "'lost'", "NULL", 0),
        ];
        let mut rows = Vec::new();
        for (n, holder, state, reason, frozen, failures) in states {
            let id = card(n);
            let activated = if [3, 6, 7].contains(&n) {
                "NULL".to_owned()
            } else {
                BEGAN.to_string()
            };
            let sent = if state == "sent" {
                NOW.to_string()
            } else {
                "NULL".to_owned()
            };
            rows.push(format!(
                "INSERT INTO cards.card VALUES ('{id}', '{holder}', NULL, 'sample', 'ref-{n}', \
                 '4242', 'sample', 'wallet', 'physical', 'classic', 'plain', 'full', '{WALLET}', \
                 'XAF', '2029-12', '{state}', {reason}, {frozen}, 'home', NULL, NULL, NULL, NULL, \
                 NULL, {failures}, NULL, 'none', false, 1, false, false, 1, {BEGAN}, {sent}, \
                 {activated}, NULL, gen_random_uuid());
                 INSERT INTO cards.control VALUES ('{id}', NULL, NULL, NULL, \
                 '{{\"switches\":[true,false,true,true,false],\"blocked\":[\"gambling\"],\
                 \"unlocks\":[],\"regions\":[],\"temporary\":[],\"merchants\":[]}}', 1, \
                 gen_random_uuid());"
            ));
        }
        rows.push(format!(
            "INSERT INTO cards.authorisation VALUES ('01920000-0000-7000-8000-0000000000aa', \
             '{}', 'sample', 'auth-0', sha256('x'), 'chip', 'grocery', 'XA', 500, 'XAF', 500, \
             'XAF', 0, 'held', NULL, '{MOVEMENT}', false, '2026-11-30', '2026-11', 0, {BEGAN}, \
             false, false, gen_random_uuid());",
            card(1)
        ));
        world.by_the_owner(&rows.join("\n"));
        world
    }

    /// Writes what no operation could write at once, to set up a situation.
    pub(crate) fn by_the_owner(&self, statements: &str) {
        let tables = ["card", "control", "authorisation"];
        let each = |to: &str| {
            tables
                .map(|t| format!("ALTER TABLE cards.{t} {to} TRIGGER ALL;"))
                .join(" ")
        };
        let _ = self.db.ask(&format!(
            "{} {statements} {} ALTER TABLE cards.card ENABLE ALWAYS TRIGGER guard_card;
             ALTER TABLE cards.authorisation ENABLE ALWAYS TRIGGER guard_authorisation;",
            each("DISABLE"),
            each("ENABLE")
        ));
    }

    pub(crate) fn context(&self) -> Context {
        self.db.context("cards", "stf_1")
    }

    /// Writes with the rights of the module, as a changed program would.
    pub(crate) fn as_module(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'card.Freeze', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE cards_write";
        self.db
            .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"])
    }

    pub(crate) fn state_of(&self, n: u32) -> String {
        self.db.ask(&format!(
            "SELECT state FROM cards.card WHERE id = '{}'",
            card(n)
        ))
    }
}

/// The answer of an operation, or the code with which it ends.
pub(crate) type Answer = Result<Value, String>;

/// Who asks, and what has been shown.
#[derive(Clone, Copy)]
pub(crate) enum Who {
    /// The person of the cards, with an approval.
    Me,
    /// The same person with a session only.
    Session,
    /// Another person, with an approval.
    Other,
    Staff,
    /// The connector of the processor.
    Processor,
    /// A connector that did not issue the cards.
    Stranger,
}

impl World {
    /// A key that no call has used.
    pub(crate) fn key(&self) -> u32 {
        self.keys.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) async fn send(&self, who: Who, key: u32, name: &str, request: Value) -> Answer {
        let found = OPERATIONS.iter().find(|o| o.name == name).unwrap();
        let ask = |caller| Ask::new(found, caller).unwrap();
        let person = || ask(Caller::Customer).showing(&[Approval::Approve]);
        let ask = match who {
            Who::Me => person(),
            Who::Session => ask(Caller::Customer).showing(&[Approval::Session]),
            Who::Other => person().another(),
            Who::Staff => ask(Caller::Staff),
            Who::Processor => ask(Caller::Connector).from_connector("sample"),
            Who::Stranger => ask(Caller::Connector).from_connector("another"),
        };
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call = ask.call().unwrap().with_key(key);
        match dispatch(self, &call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    pub(crate) async fn by(&self, who: Who, name: &str, request: Value) -> Answer {
        self.send(who, self.key(), name, request).await
    }

    pub(crate) async fn me(&self, name: &str, request: Value) -> Answer {
        self.by(Who::Me, name, request).await
    }

    pub(crate) async fn processor(&self, name: &str, request: Value) -> Answer {
        self.by(Who::Processor, name, request).await
    }

    /// A payment of this amount at a shop at home with the card of this reference.
    pub(crate) async fn pay(&self, card_ref: &str, reference: &str, minor: i64) -> Answer {
        self.processor("HandleAuthorisation", payment(card_ref, reference, minor))
            .await
    }

    /// The decision and reason of a payment, as `approve` or `category`.
    pub(crate) async fn decided(&self, card_ref: &str, reference: &str, minor: i64) -> String {
        decision(&self.pay(card_ref, reference, minor).await)
    }

    pub(crate) fn ask(&self, question: &str) -> String {
        self.db.ask(question)
    }

    /// How many events of this name were written.
    pub(crate) fn events(&self, name: &str) -> String {
        self.ask(&format!(
            "SELECT count(*) FROM cards.kit_outbox WHERE kind = 'card.{name}.v1'"
        ))
    }

    /// Lets this much time pass for the module.
    pub(crate) fn after(&self, time: Duration) {
        let later = NOW + i64::try_from(time.as_millis()).unwrap();
        self.clock.set(Instant::from_unix_millis(later).unwrap());
    }

    pub(crate) async fn run_due(&self) {
        self.module.run_due(&mut self.context()).await.unwrap();
    }
}

pub(crate) const DAY: Duration = Duration::from_hours(24);

pub(crate) fn decision(answer: &Answer) -> String {
    match answer {
        Ok(a) if a["decision"] == "CARD_DECISION_APPROVE" => "approve".to_owned(),
        Ok(a) => a["reason"].as_str().unwrap().to_owned(),
        Err(code) => code.clone(),
    }
}

pub(crate) fn amount(currency: &str, minor: i64) -> Value {
    json!({ "currencyCode": currency, "minorUnits": minor.to_string() })
}

pub(crate) fn payment(card_ref: &str, reference: &str, minor: i64) -> Value {
    json!({
        "authorisationRef": reference, "cardRef": card_ref,
        "kind": "CARD_REQUEST_KIND_PAYMENT", "channel": "CARD_CHANNEL_CHIP",
        "amount": amount("XAF", minor), "billingAmount": amount("XAF", minor),
        "merchant": { "merchantRef": "shop-1", "name": "Corner Shop",
            "category": "grocery", "country": "XA" },
        "standIn": false, "statement": "c3RhdGVtZW50",
    })
}

/// A request for a card of the classic product.
pub(crate) fn order(form: &str) -> Value {
    json!({
        "kind": "CARD_KIND_WALLET", "form": format!("CARD_FORM_{form}"),
        "productCode": "classic", "designCode": "plain", "fundingRef": WALLET,
        "nameForm": "full",
    })
}
