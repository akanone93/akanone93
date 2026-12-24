// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, and the parts around the module.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use kit_contract::{Admitted, Declared, Principal, UuidText, testing::Ask};
use kit_db::{Context, Tx};
use kit_ids::{Clock, FixedClock, Instant, SeededRandom, SystemClock};
use kit_money::Ppm;
use kit_testdb::TestDb;
use settlement::*;

pub(crate) const MERCHANT: &str = "mer_01m8qedc00e008000000000001";
pub(crate) const PARTY: &str = "pty_01jv000000e00800000000000a";
pub(crate) const ACCOUNT: &str = "lac_01m8qedc00e008000000000001";

#[derive(Default)]
pub(crate) struct State {
    pub(crate) lines: Vec<Line>,
    pub(crate) debt: i64,
    pub(crate) reserve: i64,
    pub(crate) book_fails: bool,
    pub(crate) suspended: bool,
    pub(crate) may_decide: bool,
    pub(crate) lose_answer: bool,
    pub(crate) payments: HashMap<String, Payment>,
    pub(crate) submitted: Vec<(String, i64, String)>,
    pub(crate) today: String,
}

#[derive(Default)]
pub(crate) struct Parts(pub(crate) Mutex<State>);

impl Parts {
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }
}

fn movement(n: usize) -> String {
    kit_ids::MovementId::new(&SystemClock, &SeededRandom::new(n as u64)).to_string()
}

pub(crate) fn line(seq: i64, gross: i64, fee: i64, tax: i64) -> Line {
    Line {
        seq,
        kind: SettlementLineKind::Payment,
        movement_id: movement(1000 + usize::try_from(seq).unwrap()),
        relates_to: None,
        reference: "R1".to_owned(),
        order_reference: None,
        shop_id: None,
        gross,
        fee,
        tax,
        net: gross - fee - tax,
        commission: None,
    }
}

impl Outside for Parts {
    async fn lines(&self, account: &str, from: i64, _: Option<i64>) -> Result<Statement, NoAnswer> {
        let state = self.state();
        let opening: i64 = state
            .lines
            .iter()
            .filter(|l| l.seq < from)
            .map(|l| l.net)
            .sum();
        let lines: Vec<Line> = state
            .lines
            .iter()
            .filter(|l| l.seq >= from)
            .cloned()
            .collect();
        let closing = opening + lines.iter().map(|l| l.net).sum::<i64>();
        let (account_id, currency) = (account.to_owned(), "ETB".to_owned());
        Ok(Statement {
            account_id,
            currency,
            opening,
            closing,
            lines,
        })
    }
    async fn balances(&self, _: &str, _: &str) -> Result<Balances, NoAnswer> {
        let state = self.state();
        Ok(Balances {
            reserve: state.reserve,
            debt: state.debt,
        })
    }
    async fn book(&self, _: &mut Tx<'_>, booking: &Booking<'_>) -> Result<Vec<String>, NoAnswer> {
        let mut state = self.state();
        if state.book_fails {
            return Err(NoAnswer);
        }
        state.reserve += booking.reserve_keep - booking.reserve_release;
        state.debt -= booking.debt_recovery;
        Ok(Vec::new())
    }
    async fn pay(&self, order: &PayOrder) -> Payment {
        let mut state = self.state();
        state.submitted.push((
            order.key.clone(),
            order.amount,
            order.destination_id.clone(),
        ));
        let n = state.submitted.len();
        let done = Payment::Completed {
            movement_id: movement(n),
            amount: order.amount,
        };
        // The same key is the same payment.
        let kept = state
            .payments
            .entry(order.key.clone())
            .or_insert(done)
            .clone();
        if state.lose_answer {
            Payment::Unknown
        } else {
            kept
        }
    }
    async fn payment(&self, key: &str) -> Payment {
        let state = self.state();
        if state.lose_answer {
            return Payment::Unknown;
        }
        state.payments.get(key).cloned().unwrap_or(Payment::NotSent)
    }
    async fn register(&self, order: &Registration<'_>) -> Result<Destination, NoAnswer> {
        Ok(entry(order.account_id, order.counterparty, order.party_id))
    }
    async fn destination(&self, id: &str) -> Result<Option<Destination>, NoAnswer> {
        Ok(Some(entry(id, MERCHANT, PARTY)))
    }
    async fn end_destination(&self, _: &str) -> Result<Destination, NoAnswer> {
        Err(NoAnswer)
    }
    async fn wallet_of(&self, _: &str, _: &str) -> Option<String> {
        Some("wallet-1".to_owned())
    }
    async fn standing(&self, _: &str) -> Standing {
        if self.state().suspended {
            Standing::Suspended
        } else {
            Standing::Active
        }
    }
    async fn acts_for(&self, _: &Principal, counterparty: &str) -> bool {
        counterparty == MERCHANT
    }
    async fn may_decide(&self, _: &Decision<'_>) -> bool {
        self.state().may_decide
    }
    async fn charge(&self, _: &str, _: &str, _: i64) -> Option<i64> {
        Some(2300)
    }
    async fn scheduled(&self, schedule: &str, _: u32) -> bool {
        schedule == "daily"
    }
    async fn terms(&self, _: &str) -> Option<Terms> {
        Some(Terms {
            business_date: self.state().today.clone(),
            money_step: 100_000_000,
            instant_per_day: 1,
            schedule_days: 35,
            new_account_days: 30,
            average_factor: 3,
            average_of: 10,
            refund_share: Ppm::new(50_000).unwrap(),
            arrival: SystemClock.now(),
        })
    }
}

fn entry(id: &str, counterparty: &str, party: &str) -> Destination {
    Destination {
        destination_id: id.to_owned(),
        counterparty: counterparty.to_owned(),
        party_id: party.to_owned(),
        active: true,
        ended: false,
        usable_from: Some(Instant::from_unix_millis(1_000_000_000_000).unwrap()),
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) parts: Arc<Parts>,
    pub(crate) module: SettlementModule<Parts>,
}

pub(crate) fn agreement(minimum: i64, share: i32) -> Agreement {
    Agreement {
        agreement_id: "00000000-0000-4000-8000-000000000001".to_owned(),
        counterparty: MERCHANT.to_owned(),
        currency: "ETB".to_owned(),
        party_id: PARTY.to_owned(),
        account_id: ACCOUNT.to_owned(),
        profile: "standard".to_owned(),
        schedule: "daily".to_owned(),
        delay_days: 0,
        minimum,
        reserve_share: share,
        reserve_days: 90,
        reserve_max: 100_000_000,
        to_wallet: true,
        destination_id: Some("wallet-1".to_owned()),
        instant: true,
        valid_from: Instant::from_unix_millis(1_000_000_000_000).unwrap(),
    }
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(settlement::MIGRATIONS).await;
        let parts = Arc::new(Parts::default());
        "2026-12-01".clone_into(&mut parts.state().today);
        parts.state().may_decide = true;
        let clock = Arc::new(FixedClock::new(SystemClock.now()));
        let random = Arc::new(SeededRandom::new(7));
        let module = SettlementModule::new(clock, random, Arc::clone(&parts));
        Self { db, parts, module }
    }

    /// The same with an agreement in force.
    pub(crate) async fn agreed(minimum: i64, share: i32) -> Self {
        let world = Self::new().await;
        let (mut context, agreed) = (world.context(), agreement(minimum, share));
        let stored = world
            .module
            .put_agreement(&mut context, &agreed)
            .await
            .unwrap();
        assert_eq!(stored, Ok(1));
        world
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("settlement", "stf_1")
    }

    pub(crate) async fn cut(&self) -> Option<String> {
        let mut context = self.context();
        self.module
            .cut_off(&mut context, MERCHANT, "ETB")
            .await
            .unwrap()
    }

    pub(crate) fn ask(&self, question: &str) -> String {
        self.db.ask(question)
    }

    /// Writes as the role of the module and returns why the database refuses.
    pub(crate) fn refused(&self, statement: &str) -> String {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'settlement.Close', \
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE settlement_write";
        let run = ["BEGIN", cause, role, statement, "COMMIT"];
        format!("{:?}", self.db.psql("settlement", &run).unwrap_err())
    }
}

/// An admitted call with a key of its own.
pub(crate) fn admitted<O: Declared>(caller: kit_contract::Caller, key: u8) -> Admitted<O> {
    let call = Ask::new(O::OPERATION, caller).unwrap().call().unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-0000000000{key:02x}")).unwrap();
    Admitted::check(&call.with_key(key)).unwrap()
}
