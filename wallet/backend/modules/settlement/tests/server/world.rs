// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, and the parts around the module.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kit_contract::{Admitted, Declared, Principal, UuidText, testing::Ask};
use kit_db::{Context, Tx};
use kit_flow::{Boundaries, StopAt};
use kit_ids::{Clock, FixedClock, Instant, SeededRandom, SystemClock};
use kit_money::Ppm;
use kit_testdb::TestDb;
use settlement::*;

pub(crate) const MERCHANT: &str = "mer_01m8qedc00e008000000000001";
pub(crate) const PARTY: &str = "pty_01jv000000e00800000000000a";
pub(crate) const ACCOUNT: &str = "lac_01m8qedc00e008000000000001";

#[derive(Default)]
pub(crate) struct State {
    pub(crate) far: crate::far::Far,
    pub(crate) guard_ends: bool,
    pub(crate) ended_entries: Vec<String>,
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
    /// The business days cannot be read.
    pub(crate) no_business_days: bool,
    /// The next date of the schedule cannot be read.
    pub(crate) no_next_date: bool,
    /// What the port claims as the next date of the schedule.
    pub(crate) next_payout: Option<i64>,
    /// What the port claims as the end of the business day.
    pub(crate) day_end: Option<i64>,
    /// A hostile ledger that returns lines after `until`.
    pub(crate) ignores_until: bool,
    /// What a hostile ledger claims instead of what was asked for.
    pub(crate) wrong_account: Option<String>,
    pub(crate) wrong_currency: Option<String>,
    pub(crate) currency: Option<String>,
    pub(crate) money_step: Option<i64>,
    /// Answers that replace those of `movement`, one for each question, in order.
    pub(crate) script: VecDeque<Payment>,
    /// The next submission waits here before it answers.
    pub(crate) stall: Option<Arc<tokio::sync::Semaphore>>,
    /// The account is new in the register until the test says otherwise.
    pub(crate) accounts: HashMap<String, Destination>,
    pub(crate) register_fails: bool,
    /// The register does not answer about an entry.
    pub(crate) destination_down: bool,
    /// The register does not know this account.
    pub(crate) unknown_account: Option<String>,
    /// The next new submission fails and moves nothing.
    pub(crate) fail_next: bool,
    pub(crate) confirmed: Vec<kit_contract::Confirmation>,
    pub(crate) holds: Vec<i64>,
}

#[derive(Default)]
pub(crate) struct Parts(pub(crate) Mutex<State>);

static MOVEMENTS: AtomicUsize = AtomicUsize::new(1);

/// An ID that no other movement of the tests has.
pub(crate) fn fresh_movement() -> String {
    movement(MOVEMENTS.fetch_add(1, Ordering::SeqCst))
}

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
        posted_at: Instant::from_unix_millis(1_000_000_000_000).unwrap(),
    }
}

/// A moment so many days before now.
pub(crate) fn days_ago(days: i64) -> Instant {
    let millis = SystemClock.now().unix_millis() - days * 86_400_000;
    Instant::from_unix_millis(millis).unwrap()
}

impl Outside for Parts {
    async fn lines(
        &self,
        account: &str,
        from: i64,
        until: Option<i64>,
    ) -> Result<Statement, NoAnswer> {
        let state = self.state();
        let until = until.filter(|_| !state.ignores_until);
        let before = |l: &&Line| until.is_none_or(|until| l.posted_at.unix_millis() < until);
        let add = |sum: i64, l: &Line| sum.wrapping_add(l.net);
        let opening = state.lines.iter().filter(|l| l.seq < from).fold(0, add);
        let lines: Vec<Line> = state
            .lines
            .iter()
            .filter(|l| l.seq >= from)
            .take_while(before)
            .cloned()
            .collect();
        let closing = lines.iter().fold(opening, add);
        let currency = state.currency.clone().unwrap_or_else(|| "ETB".to_owned());
        Ok(Statement {
            account_id: state
                .wrong_account
                .clone()
                .unwrap_or_else(|| account.to_owned()),
            currency: state.wrong_currency.clone().unwrap_or(currency),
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
        state.holds.push(booking.hold);
        Ok(Vec::new())
    }
    async fn pay(&self, order: &PayOrder) -> Payment {
        let stall = self.state().stall.take();
        if let Some(stall) = stall {
            stall.acquire().await.unwrap().forget();
        }
        let mut state = self.state();
        state.submitted.push((
            order.key.clone(),
            order.amount,
            order.destination_id.clone(),
        ));
        if let Some(answer) = state.script.pop_front() {
            state.payments.insert(order.key.clone(), answer.clone());
            return answer;
        }
        if state.fail_next && !state.payments.contains_key(&order.key) {
            state.fail_next = false;
            let failed = Payment::Failed {
                movement_id: None,
                reason: "refused_by_bank".to_owned(),
            };
            state.payments.insert(order.key.clone(), failed.clone());
            return failed;
        }
        let done = Payment::Completed {
            movement_id: fresh_movement(),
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
        let mut state = self.state();
        if let Some(answer) = state.script.pop_front() {
            return answer;
        }
        if state.lose_answer {
            return Payment::Unknown;
        }
        state.payments.get(key).cloned().unwrap_or(Payment::NotSent)
    }
    async fn register(&self, order: &Registration<'_>) -> Result<Option<Destination>, NoAnswer> {
        let mut state = self.state();
        state.confirmed.push(order.confirmation.clone());
        if state.register_fails {
            return Err(NoAnswer);
        }
        if state.unknown_account.as_deref() == Some(order.account_id) {
            return Ok(None);
        }
        let known = state.accounts.get(order.account_id).cloned();
        Ok(Some(known.unwrap_or_else(|| {
            entry(order.account_id, order.counterparty, order.party_id)
        })))
    }
    async fn destination(&self, id: &str) -> Result<Option<Destination>, NoAnswer> {
        if self.state().destination_down {
            return Err(NoAnswer);
        }
        let known = self.state().accounts.get(id).cloned();
        Ok(Some(known.unwrap_or_else(|| entry(id, MERCHANT, PARTY))))
    }
    async fn end_destination(&self, id: &str) -> Result<Destination, NoAnswer> {
        let mut state = self.state();
        if !state.guard_ends {
            return Err(NoAnswer);
        }
        state.ended_entries.push(id.to_owned());
        let mut ended = entry(id, MERCHANT, PARTY);
        ended.ended = true;
        Ok(ended)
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
    async fn business_day_end(&self, _: &str, days_back: u32) -> Option<Instant> {
        let state = self.state();
        if state.no_business_days {
            return None;
        }
        match state.day_end {
            Some(at) => Instant::from_unix_millis(at).ok(),
            None => Some(days_ago(i64::from(days_back))),
        }
    }
    async fn next_payout(&self, _: &str) -> Option<Instant> {
        let state = self.state();
        if state.no_next_date {
            return None;
        }
        match state.next_payout {
            Some(at) => Instant::from_unix_millis(at).ok(),
            None => Some(days_ago(-1)),
        }
    }
    async fn terms(&self, _: &str) -> Option<Terms> {
        let (business_date, money_step) = {
            let state = self.state();
            (state.today.clone(), state.money_step.unwrap_or(100_000_000))
        };
        Some(Terms {
            business_date,
            money_step,
            instant_per_day: 1,
            schedule_days: 35,
            new_account_days: 30,
            average_factor: 3,
            average_of: 10,
            refund_share: Ppm::new(50_000).unwrap(),
            arrival: SystemClock.now(),
            exception_due: days_ago(-1),
        })
    }
}

pub(crate) fn entry(id: &str, counterparty: &str, party: &str) -> Destination {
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
    pub(crate) db: Arc<TestDb>,
    pub(crate) parts: Arc<Parts>,
    pub(crate) module: SettlementModule<Parts>,
    pub(crate) stop: Arc<StopAt>,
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
        float_ceiling: None,
        valid_from: Instant::from_unix_millis(1_000_000_000_000).unwrap(),
    }
}

impl World {
    pub(crate) async fn new() -> Self {
        Self::on(Arc::new(TestDb::new(settlement::MIGRATIONS).await))
    }

    /// Parts and a module of their own over a database that another world has too.
    pub(crate) fn on(db: Arc<TestDb>) -> Self {
        let parts = Arc::new(Parts::default());
        "2026-12-01".clone_into(&mut parts.state().today);
        parts.state().may_decide = true;
        let clock = Arc::new(FixedClock::new(SystemClock.now()));
        let random = Arc::new(SeededRandom::new(7));
        let stop = Arc::new(StopAt::default());
        let module = SettlementModule::new(clock, random, Arc::clone(&parts))
            .watched_by(Boundaries::watched(stop.clone()));
        Self {
            db,
            parts,
            module,
            stop,
        }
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

/// The database refuses this statement of the role of the module, and not because it is wrong.
pub(crate) fn refused_by(world: &World, statement: &str) {
    let why = world.refused(statement);
    let known = ["WC001", "WC002", "WC003", "23514", "23502", "42501"];
    assert!(
        known.iter().any(|code| why.contains(code)),
        "{statement}\n{why}"
    );
}

/// An admitted call with a key of its own.
pub(crate) fn admitted<O: Declared>(caller: kit_contract::Caller, key: u32) -> Admitted<O> {
    let call = Ask::new(O::OPERATION, caller).unwrap().call().unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012x}")).unwrap();
    Admitted::check(&call.with_key(key)).unwrap()
}
