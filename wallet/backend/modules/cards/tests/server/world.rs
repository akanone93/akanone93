// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, and the ways in which the tests call the module.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::hmac;
use cards::{CardModule, OPERATIONS, Parts};
use kit_contract::testing::Ask;
use kit_contract::{Approval, Body, Caller, Halted, UuidText};
use kit_db::Context;
use kit_flow::{Boundaries, StopAt};
use kit_ids::{Clock, FixedClock, Instant, SeededRandom};
use kit_testdb::TestDb;
use serde_json::{Value, json};

use crate::fakes::Fakes;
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

const CODE_KEY: [u8; 32] = [7; 32];

/// What is kept of a code: HMAC-SHA-256 over the use, the order and the code, each with its
/// length in eight bytes before it.
pub(crate) fn code_mark(order: &str, code: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, &CODE_KEY);
    let mut whole = Vec::new();
    for part in ["cash code hash v1", order, code] {
        whole.extend(u64::try_from(part.len()).unwrap().to_be_bytes());
        whole.extend(part.as_bytes());
    }
    let mark = hmac::sign(&key, &whole);
    let digits = mark.as_ref().iter().flat_map(|b| [b >> 4, b & 15]);
    digits
        .filter_map(|d| char::from_digit(u32::from(d), 16))
        .collect()
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) outside: Fakes,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) module: CardModule,
    keys: AtomicU32,
    pub(crate) stop: Arc<StopAt>,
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
            cash: Arc::new(outside.clone()),
            rates: Arc::new(outside.clone()),
            code_key: CODE_KEY,
            alerts: Arc::new(outside.clone()),
            configuration: Arc::new(outside.clone()),
            clock: shared,
            random: Arc::new(SeededRandom::new(1)),
        };
        let stop = Arc::new(StopAt::default());
        let module = CardModule::new(parts).watched_by(Boundaries::watched(stop.clone()));
        let keys = AtomicU32::new(1);
        Self {
            db,
            outside,
            clock,
            module,
            keys,
            stop,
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
        for (n, of) in [(1, 1), (2, 2)] {
            rows.push(format!(
                "INSERT INTO cards.online_approval VALUES ('01920000-0000-7000-8000-00000000000{n}', \
                 '{}', 'sample', 'seed-{n}', sha256('x'), 100, 'XAF', 'shop-1', 'c3RhdGVtZW50', \
                 {}, NULL, 'waiting', NULL, false, gen_random_uuid());
                 INSERT INTO cards.token VALUES ('sample', 'token-{n}', '{}', 'sample_wallet', \
                 'phone', 'active', 0, false, gen_random_uuid());",
                card(of),
                NOW + 120_000,
                card(1),
            ));
        }
        world.by_the_owner(&rows.join("\n"));
        world
    }

    /// Writes what no operation could write at once, to set up a situation.
    pub(crate) fn by_the_owner(&self, statements: &str) {
        let tables = [
            "card",
            "control",
            "authorisation",
            "online_approval",
            "token",
            "dispute",
            "debt",
            "request",
            "cash_order",
            "cash_question",
        ];
        let each = |to: &str| {
            tables
                .map(|t| format!("ALTER TABLE cards.{t} {to} TRIGGER ALL;"))
                .join(" ")
        };
        let _ = self.db.ask(&format!(
            "{} {statements} {} ALTER TABLE cards.card ENABLE ALWAYS TRIGGER guard_card;
             ALTER TABLE cards.authorisation ENABLE ALWAYS TRIGGER guard_authorisation;
             ALTER TABLE cards.online_approval ENABLE ALWAYS TRIGGER guard_online;
             ALTER TABLE cards.token ENABLE ALWAYS TRIGGER guard_token;
             ALTER TABLE cards.debt ENABLE ALWAYS TRIGGER guard_debt;
             ALTER TABLE cards.dispute ENABLE ALWAYS TRIGGER guard_dispute;
             ALTER TABLE cards.cash_order ENABLE ALWAYS TRIGGER guard_cash;
             ALTER TABLE cards.cash_question ENABLE ALWAYS TRIGGER guard_cash_question;",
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
    /// The module of the messages.
    Messages,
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
            Who::Messages => ask(Caller::System),
        };
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call = ask.call().unwrap().with_key(key);
        match Box::pin(dispatch(self, &call, name, Body::new(request))).await {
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

    /// How many events of this name were written. Each event names the holder of its card.
    pub(crate) fn events(&self, name: &str) -> String {
        let strange = self.ask(
            "SELECT count(*) FROM cards.kit_outbox AS o LEFT JOIN cards.card AS c \
             ON c.id = o.subject WHERE o.data::jsonb->>'partyId' IS DISTINCT FROM c.holder",
        );
        assert_eq!(strange, "0", "an event without the holder of its card");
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
