// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, and the parts around the module as the tests play them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use kit_contract::testing::{Ask, OTHER_PERSON, PERSON};
use kit_contract::{Admitted, Call, Caller, Code, Declared, Halted, UuidText, Wire};
use kit_db::{Cause, Context};
use kit_flow::{Boundaries, StopAt};
use kit_ids::{FixedClock, Instant, SeededRandom};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use serde_json::{Value, json};
use transfers::*;

pub(crate) const ME: &str = PERSON;
pub(crate) const BOB: &str = "pty_01jv000000e00800000000000m";
pub(crate) const HIDDEN: &str = "pty_01jv000000e00800000000000n";
pub(crate) const NEWCOMER: &str = OTHER_PERSON;
pub(crate) const NOW: &str = "2026-12-01T09:15:04.120Z";

pub(crate) fn wallet_id(n: u32) -> String {
    format!("wal_01m8qedc00e00800000000000{n}")
}

pub(crate) fn payee_id(n: u32) -> String {
    format!("pye_01m8qedc00e00800000000000{n}")
}

pub(crate) fn phone(n: u32) -> String {
    format!("+99991100000{n}")
}

pub(crate) fn birr(amount: i64) -> Money {
    Money::new(Currency::parse("ETB").unwrap(), amount)
}

fn wallet(n: u32, owner: &str, currency: &str) -> Wallet {
    Wallet {
        wallet_id: wallet_id(n),
        owner: owner.to_owned(),
        number: format!("10000000000{n}"),
        currency: Currency::parse(currency).unwrap(),
        may_receive: true,
    }
}

fn person(party: &str, name: &str, n: u32, wallet: Wallet) -> Person {
    Person {
        party_id: party.to_owned(),
        name: name.to_owned(),
        phones: vec![phone(n)],
        wallet: Some(wallet),
    }
}

/// How the other side answers a name check.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Names {
    Compares,
    Silent,
    Down,
    Offers,
}

/// What movement does with a quote.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Engine {
    Carries,
    /// As movement today: only between wallets.
    OnlyWallets,
    Unknown,
    OtherAmount,
    OtherReceiver,
    /// More leaves the source than the amount and the charges say.
    HiddenCharge,
    OldQuote,
    /// The quote holds every field that movement can give.
    Full,
    /// A limit of the customer is reached.
    OverLimit,
    /// New terms were not accepted in time: only what stays with the customer is quoted.
    TermsOpen,
}

#[derive(Clone, Copy)]
pub(crate) enum Returns {
    Sent,
    Less,
    NotBuilt,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch of the stand-in is its own"
)]
pub(crate) struct State {
    pub(crate) people: Vec<Person>,
    pub(crate) wallets: Vec<Wallet>,
    pub(crate) aliases: BTreeMap<String, BankAccount>,
    pub(crate) notes: BTreeMap<String, String>,
    pub(crate) accounts: BTreeMap<String, BankAccount>,
    /// What the parts were asked, in order.
    pub(crate) calls: Vec<&'static str>,
    pub(crate) asks: Vec<QuoteAsk>,
    /// Amount, fees and taxes that the outlet was asked to record; nothing for a question.
    pub(crate) served: Vec<Option<[i64; 3]>>,
    pub(crate) quotes: BTreeMap<[u8; 16], u32>,
    references: BTreeMap<[u8; 16], String>,
    pub(crate) names: Names,
    /// What the register of reported accounts says; nothing where it does not answer.
    pub(crate) reported: Option<Reported>,
    /// Every bank has left the network.
    pub(crate) banks_gone: bool,
    pub(crate) engine: Engine,
    pub(crate) rules: Rules,
    pub(crate) bank_name: String,
    pub(crate) today: String,
    pub(crate) minute: u32,
    pub(crate) closed: Vec<String>,
    pub(crate) engine_runs: crate::engine::Runs,
    /// Whether quotes are far from running out.
    pub(crate) lasting: bool,
    pub(crate) corridor_open: bool,
    /// What the corridor lists, and what of it the data of the sender lack.
    pub(crate) corridor_items: Vec<String>,
    pub(crate) sender_lacks: Vec<String>,
    /// `transfers.partyData` of the pack.
    pub(crate) party_data: Vec<PartyData>,
    /// How the partner answers a cancellation and what it holds.
    pub(crate) cancels: CancelOutcome,
    pub(crate) partner: Option<RemitReport>,
    /// The partner does not answer at all.
    pub(crate) partner_down: bool,
    /// How movement credits a returned transfer.
    pub(crate) returns: Returns,
    /// The network takes no recall.
    pub(crate) network_down: bool,
    pub(crate) notes_down: bool,
    /// The answer of `party.CheckRight`; nothing where the part does not answer.
    pub(crate) may_act: Option<bool>,
    /// What it was asked.
    pub(crate) wishes: Vec<Value>,
}

impl State {
    fn new() -> Self {
        let wallets = vec![
            wallet(1, ME, "ETB"),
            wallet(2, BOB, "ETB"),
            wallet(3, ME, "ETB"),
            wallet(4, ME, "USD"),
            wallet(5, HIDDEN, "ETB"),
            wallet(6, NEWCOMER, "ETB"),
        ];
        let owned = [
            (ME, "Me Myself", 0),
            (BOB, "Abeba Bekele", 1),
            (HIDDEN, "Hidden Person", 2),
        ];
        let people = owned.map(|(party, name, number)| {
            let first = wallets.iter().find(|w| w.owner == party).cloned();
            person(party, name, number, first.unwrap())
        });
        let account = BankAccount {
            bank_code: "BANKA".to_owned(),
            number: "100200305".to_owned(),
        };
        Self {
            people: people.to_vec(),
            wallets,
            aliases: BTreeMap::from([(phone(5), account)]),
            notes: BTreeMap::new(),
            accounts: BTreeMap::new(),
            calls: Vec::new(),
            asks: Vec::new(),
            served: Vec::new(),
            quotes: BTreeMap::new(),
            references: BTreeMap::new(),
            names: Names::Compares,
            reported: Some(Reported::NoRegister),
            banks_gone: false,
            engine: Engine::Carries,
            rules: Rules {
                check_max_age: Duration::from_hours(4320),
                check_timeout: Duration::from_secs(1),
                stop_on_timeout: false,
                lookups_per_hour: 10,
                lookups_per_day: 50,
                ways: kit_contract::Names::of(["bank_account", "claim_transfer"]).unwrap(),
                findable_default: TransferFindable::Everyone,
                run_minute: 360,
                retry_minutes: [Some(720), Some(1080), None, None, None],
                pause_after: 3,
                preview_count: 3,
                run_lease: Duration::from_secs(60),
                request_lifetime: Duration::from_hours(168),
                requests_per_day: 4,
                requests_per_receiver: 2,
                recall_window: Duration::from_hours(720),
                recall_answer_time: Duration::from_hours(168),
                claim_lifetime: Duration::from_hours(168),
                return_at_original_rate: true,
            },
            today: "2026-12-01".to_owned(),
            minute: 540,
            closed: Vec::new(),
            engine_runs: crate::engine::Runs::default(),
            lasting: false,
            returns: Returns::Sent,
            network_down: false,
            notes_down: false,
            may_act: Some(true),
            wishes: Vec::new(),
            corridor_open: true,
            corridor_items: vec!["payee.name".to_owned()],
            sender_lacks: Vec::new(),
            party_data: Vec::new(),
            cancels: CancelOutcome::Unclear,
            partner: None,
            partner_down: false,
            bank_name: "Abeba Bekele".to_owned(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Around(Mutex<Option<State>>);

impl Around {
    pub(crate) fn state(&self) -> Held<'_> {
        Held(self.0.lock().unwrap())
    }

    pub(crate) fn called(&self, what: &'static str) {
        self.state().calls.push(what);
    }

    pub(crate) fn reference(&self, prefix: &str, key: [u8; 16]) -> String {
        let mut state = self.state();
        let next = state.references.len().saturating_add(1);
        let reference = format!("{prefix}_01m8qedc00e00800000000{next:04}");
        state.references.entry(key).or_insert(reference).clone()
    }
}

pub(crate) struct Held<'a>(MutexGuard<'a, Option<State>>);

impl core::ops::Deref for Held<'_> {
    type Target = State;

    fn deref(&self) -> &State {
        self.0.as_ref().unwrap()
    }
}

impl core::ops::DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut State {
        self.0.as_mut().unwrap()
    }
}

/// An admitted call of this caller with this key.
pub(crate) fn admitted<O: Declared>(caller: Caller, key: u32) -> Admitted<O> {
    let call: Call = Ask::new(O::OPERATION, caller).unwrap().call().unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    Admitted::check(&call.with_key(key)).unwrap()
}

pub(crate) fn request<R: Wire>(value: Value) -> R {
    R::accept(value).unwrap()
}

/// The code of a refusal; empty for an answer.
pub(crate) fn code<T, E: Into<Halted>>(outcome: Result<T, E>) -> String {
    match outcome.map_err(Into::into) {
        Ok(_) => String::new(),
        Err(Halted::Refused(refused)) => refused.failure.code().to_string(),
        Err(Halted::Unknown(_)) => "unknown".to_owned(),
    }
}

/// The code of a refusal with the names that it lists.
pub(crate) fn naming<T, E: Into<Halted>>(outcome: Result<T, E>) -> (String, Vec<&'static str>) {
    let Err(Halted::Refused(refused)) = outcome.map_err(Into::into) else {
        return ("no refusal".to_owned(), Vec::new());
    };
    let names = refused
        .failure
        .values()
        .iter()
        .filter_map(|value| match value {
            (_, kit_errors::Value::Names(names)) => Some(names),
            _ => None,
        });
    let names = names.flat_map(|names| names.iter()).collect();
    (refused.failure.code().to_string(), names)
}

pub(crate) struct World {
    pub(crate) db: Arc<TestDb>,
    pub(crate) around: Arc<Around>,
    pub(crate) module: TransferModule<Around>,
    pub(crate) stop: Arc<StopAt>,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = Arc::new(TestDb::new(transfers::MIGRATIONS).await);
        let around = Arc::new(Around(Mutex::new(Some(State::new()))));
        let clock = Arc::new(FixedClock::new(Instant::parse(NOW).unwrap()));
        let random = Arc::new(SeededRandom::new(7));
        let stop = Arc::new(StopAt::default());
        let module = TransferModule::new(clock, random, Arc::clone(&around), b"a test key")
            .watched_by(Boundaries::watched(stop.clone()));
        Self {
            db,
            around,
            module,
            stop,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("transfers", "stf_1")
    }

    /// A statement of the owner of the database, with a cause.
    pub(crate) fn owner(&self, statement: &str) {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'transfer.Test', \
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let done = self
            .db
            .psql("postgres", &["BEGIN", cause, statement, "COMMIT"]);
        done.unwrap();
    }

    /// A statement of the module by hand; the text of the refusal where it is refused.
    pub(crate) fn as_module(&self, statement: &str) -> String {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'transfer.Test', \
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE transfer_write";
        let done = self
            .db
            .psql("transfers", &["BEGIN", cause, role, statement, "COMMIT"]);
        done.err().unwrap_or_default()
    }

    pub(crate) fn count(&self, table: &str) -> u32 {
        let question = format!("SELECT count(*) FROM transfer.{table}");
        self.db.ask(&question).parse().unwrap()
    }

    /// A payee of a wallet, written by the owner of the database.
    pub(crate) fn payee(&self, n: u32, owner: &str, target: u32, saved: bool) {
        let (id, wallet) = (payee_id(n), wallet_id(target));
        let party = self
            .around
            .state()
            .wallets
            .iter()
            .find(|w| w.wallet_id == wallet)
            .map(|w| w.owner.clone());
        let party = party.unwrap();
        self.owner(&format!(
            "INSERT INTO transfer.payee (id, owner_party_id, kind, value_hash, target_party_id, \
             target_wallet_id, masked, saved) VALUES ('{id}', '{owner}', 'wallet', \
             sha256('{id}'), '{party}', '{wallet}', '•••• 000{target}', {saved})"
        ));
    }

    pub(crate) async fn prepare(
        &self,
        key: u32,
        value: Value,
    ) -> Result<PrepareResponse, kit_contract::Halt<TransferError>> {
        let mut context = self.context();
        let admitted = admitted::<op::Prepare>(Caller::Customer, key);
        self.module
            .prepare(&mut context, &admitted, request(value))
            .await
    }

    pub(crate) async fn corridors(&self, key: u32) -> Value {
        let admitted = admitted::<op::ListCorridors>(Caller::Customer, key);
        let request = request(json!({}));
        let shown = self
            .module
            .list_corridors(&mut self.context(), &admitted, request)
            .await;
        kit_contract::Wire::write(&shown.unwrap())
    }

    pub(crate) async fn resolve(
        &self,
        key: u32,
        receiver: Value,
    ) -> Result<ResolveReceiverResponse, kit_contract::Halt<TransferError>> {
        let mut context = self.context();
        let admitted = admitted::<op::ResolveReceiver>(Caller::Customer, key);
        let value = json!({ "receiver": receiver });
        self.module
            .resolve_receiver(&mut context, &admitted, request(value))
            .await
    }

    pub(crate) async fn check(
        &self,
        key: u32,
        value: Value,
    ) -> Result<CheckPayeeResponse, kit_contract::Halt<TransferError>> {
        let mut context = self.context();
        let admitted = admitted::<op::CheckPayee>(Caller::Customer, key);
        self.module
            .check_payee(&mut context, &admitted, request(value))
            .await
    }

    pub(crate) async fn add(
        &self,
        key: u32,
        value: Value,
    ) -> Result<AddPayeeResponse, kit_contract::Halt<TransferError>> {
        let mut context = self.context();
        let admitted = admitted::<op::AddPayee>(Caller::Customer, key);
        self.module
            .add_payee(&mut context, &admitted, request(value))
            .await
    }

    pub(crate) async fn instant(&self, key: u32, on: bool) {
        let mut context = self.context();
        let admitted = admitted::<op::SetInstantPayments>(Caller::Customer, key);
        let module = &self.module;
        let done: Result<_, Stop> = context
            .transaction_boxed(Cause::operation("transfer.SetInstantPayments"), |tx| {
                let admitted = &admitted;
                Box::pin(async move {
                    let asked = request(json!({ "on": on }));
                    let done = module.set_instant_payments(tx, admitted, asked).await;
                    done.map_err(|_| Stop)
                })
            })
            .await;
        assert!(done.is_ok());
    }
}

pub(crate) struct Stop;

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self
    }
}

/// A payment from the first wallet.
pub(crate) fn payment(receiver: Value, amount: i64) -> Value {
    let mut body = json!({"source": {"walletId": wallet_id(1)},
        "amount": birr(amount).write(), "name": "Abeba Bekele"});
    if let Some(fields) = body.as_object_mut() {
        fields.insert("receiver".to_owned(), receiver);
    }
    body
}

pub(crate) fn text(code: &Code) -> &str {
    code.as_str()
}
