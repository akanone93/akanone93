// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, and sources that the test controls.

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use accounts::*;
use kit_contract::testing::{Ask, OTHER_PERSON, PERSON};
use kit_contract::{Admitted, Caller, Code, Declared, EntityRef, Halted, Language, UuidText};
use kit_db::{Cause, Context};
use kit_ids::{Clock, FixedClock, Instant, MovementId, MovementReference, PartyId, Random};
use kit_money::{Currency, Money, Rate};
use kit_testdb::TestDb;

pub(crate) const NOW: &str = "2026-12-01T09:15:04.120Z";
pub(crate) const WALLET: &str = "wal_01m8qedc00e008000000000001";
pub(crate) const BANK: &str = "acc_01m8qedc00e008000000000001";
pub(crate) const SECOND_BANK: &str = "acc_01m8qedc00e008000000000002";
pub(crate) const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";
pub(crate) const NUMBER: &str = "000000004821";
pub(crate) const SECOND_NUMBER: &str = "000000009999";

pub(crate) fn at(text: &str) -> Instant {
    Instant::parse(text).unwrap()
}

pub(crate) fn money(currency: &str, minor: i64) -> Money {
    Money::new(Currency::parse(currency).unwrap(), minor)
}

pub(crate) fn code(word: &str) -> Code {
    Code::parse(word).unwrap()
}

pub(crate) fn entity(id: &str) -> EntityRef {
    EntityRef::parse(id).unwrap()
}

pub(crate) fn movement_id(end: u8) -> MovementId {
    MovementId::parse(&format!("mov_01m8qedc00e0080000000000{end:02}")).unwrap()
}

/// Gives zeros with a chosen last byte, or a count that rises.
#[derive(Default)]
pub(crate) struct Chosen(pub(crate) AtomicU8);

impl Random for Chosen {
    fn fill(&self, buffer: &mut [u8]) {
        buffer.fill(0);
        let value = self.0.load(Ordering::SeqCst);
        if let Some(last) = buffer.last_mut() {
            *last = value;
        }
        // Secrets of 16 bytes stay zero while the value is fixed by a test.
        if buffer.len() == 16 {
            buffer.fill(value.saturating_sub(1));
        }
        self.0.store(value.wrapping_add(1), Ordering::SeqCst);
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) balances: BTreeMap<String, Reading>,
    pub(crate) core: Vec<CoreAccount>,
    /// What the core reports for the other person.
    pub(crate) other_core: Vec<CoreAccount>,
    /// The ports that were asked, in their order.
    pub(crate) calls: Vec<&'static str>,
    pub(crate) movements: BTreeMap<String, Movement>,
    pub(crate) history: Vec<Item>,
    pub(crate) rate: Option<(Rate, Instant)>,
    pub(crate) down: bool,
    pub(crate) unknown: Vec<String>,
    pub(crate) verify_rate: u32,
    /// The thing whose history never answers.
    pub(crate) silent: Option<String>,
    /// The tokens that the renderer was given.
    pub(crate) tokens: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Fakes(pub(crate) Mutex<State>);

impl Fakes {
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    fn answer<'a, T: Send + 'a>(&self, value: impl FnOnce(&State) -> Option<T>) -> Asking<'a, T> {
        let state = self.state();
        let value = value(&state).filter(|_| !state.down);
        Box::pin(core::future::ready(value.ok_or(SourceDown)))
    }
}

impl Sources for Fakes {
    fn balance<'a>(&'a self, target: Target<'a>) -> Asking<'a, Reading> {
        self.answer(|s| s.balances.get(target.reference).cloned())
    }
    fn bank_accounts(&self, party: PartyId) -> Asking<'_, Vec<CoreAccount>> {
        self.state().calls.push("core");
        if self.state().silent.as_deref() == Some("core") {
            return Box::pin(core::future::pending());
        }
        self.answer(|s| {
            let own = party.to_string() != OTHER_PERSON;
            Some(if own {
                s.core.clone()
            } else {
                s.other_core.clone()
            })
        })
    }
    fn history<'a>(&'a self, target: Target<'a>, _: Option<Instant>) -> Asking<'a, History> {
        if self.state().silent.as_deref() == Some(target.reference) {
            return Box::pin(core::future::pending());
        }
        self.answer(|s| {
            Some(History {
                items: s.history.clone(),
                complete_to: at(NOW),
            })
        })
    }
    fn movement(&self, id: MovementId) -> Asking<'_, Option<Movement>> {
        self.answer(|s| Some(s.movements.get(&id.to_string()).cloned()))
    }
    fn rate(&self, _: Currency, _: Currency) -> Asking<'_, Option<(Rate, Instant)>> {
        self.answer(|s| Some(s.rate))
    }
    fn render<'a>(
        &'a self,
        content: &'a str,
        token: &'a str,
        _: AccountFormat,
        _: &'a Language,
    ) -> Asking<'a, Vec<u8>> {
        kit_document::filled(&accounts::forms::RECEIPT, content).unwrap();
        self.state().tokens.push(token.to_owned());
        self.answer(|_| Some(content.as_bytes().to_vec()))
    }
    fn reason(&self, core_code: &str) -> Option<(Code, Code)> {
        (core_code == "DORM").then(|| (code("dormant"), code("visit_branch")))
    }
    fn report_unknown(&self, core_code: &str) -> Asking<'_, ()> {
        self.state().unknown.push(core_code.to_owned());
        Box::pin(core::future::ready(Ok(())))
    }
    fn settings(&self) -> Settings {
        Settings {
            balance_cache: Duration::from_secs(0),
            stale_after: Duration::from_secs(900),
            rate_max_age: Duration::from_secs(86_400),
            index_lag: Duration::from_secs(60),
            history_online: 13,
            closed_keep: Duration::from_secs(0),
            verify_rate: self.state().verify_rate,
            source_wait: Duration::from_secs(1),
            older_wait: Duration::from_secs(300),
            main_currency: Currency::parse("XAF").unwrap(),
        }
    }
}

pub(crate) fn reading(currency: &str, available: i64, booked: i64) -> Reading {
    Reading {
        available: money(currency, available),
        booked: money(currency, booked),
        as_of: at(NOW),
        holds: Vec::new(),
    }
}

pub(crate) fn item(source: &str, movement: Option<u8>, state: AccountEntryState) -> Item {
    Item {
        source_ref: source.to_owned(),
        movement_id: movement.map(movement_id),
        network_ref: None,
        direction: AccountDirection::Out,
        amount: money("XAF", 5000),
        fee: None,
        tax: None,
        state,
        r#type: code("p2p_transfer"),
        counterparty_ref: None,
        payee_name: None,
        merchant_category: None,
        biller_kind: None,
        label_key: None,
        booked_at: (state != AccountEntryState::Pending).then(|| at(NOW)),
        created_at: at(NOW),
    }
}

pub(crate) fn movement(end: u8, state: AccountEntryState) -> Movement {
    Movement {
        id: movement_id(end),
        state,
        reference: MovementReference::parse("K7QM4T2X9PW").unwrap(),
        timeline: vec![(code("completed"), at(NOW))],
        related: None,
        amount: money("XAF", 5000),
        fee: money("XAF", 100),
        tax: money("XAF", 19),
        parties: vec!["A••• B•••".to_owned()],
        network_ref: None,
        booked_at: Some(at(NOW)),
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: AccountModule,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: Arc<Chosen>,
    pub(crate) fakes: Arc<Fakes>,
    pub(crate) desk: Arc<crate::desk::Desk>,
}

struct Shared<T>(Arc<T>);

impl Clock for Shared<FixedClock> {
    fn now(&self) -> Instant {
        self.0.now()
    }
}

impl Random for Shared<Chosen> {
    fn fill(&self, buffer: &mut [u8]) {
        self.0.fill(buffer);
    }
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(accounts::MIGRATIONS).await;
        let clock = Arc::new(FixedClock::new(at(NOW)));
        let random = Arc::new(Chosen(AtomicU8::new(1)));
        let fakes = Arc::new(Fakes::default());
        fakes.state().verify_rate = 30;
        let module = AccountModule::new(
            Arc::new(Shared(clock.clone())),
            Arc::new(Shared(random.clone())),
            fakes.clone(),
            Keys::new(&[1; 32], &[2; 32]),
        );
        let desk = Arc::new(crate::desk::Desk::default());
        let module = module.with_papers(desk.clone());
        Self {
            db,
            module,
            clock,
            random,
            fakes,
            desk,
        }
    }

    /// The same with this check of approvals wired.
    pub(crate) fn approving(mut self, approvals: impl Approvals + 'static) -> Self {
        self.module = self.module.with_approvals(Arc::new(approvals));
        self
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("accounts", "stf_1")
    }

    /// A link as an event of another module makes it.
    pub(crate) async fn linked(&self, party: &str, id: &str, kind: AccountKind, currency: &str) {
        self.held(party, id, kind, currency, AccountRight::Owner, None)
            .await;
    }

    pub(crate) async fn held(
        &self,
        party: &str,
        id: &str,
        kind: AccountKind,
        currency: &str,
        right: AccountRight,
        relation: Option<&str>,
    ) {
        let new = NewLink {
            party: PartyId::parse(party).unwrap(),
            kind,
            id: entity(id),
            right,
            relation: relation.map(entity),
            currency: Currency::parse(currency).unwrap(),
        };
        let mut context = self.context();
        context
            .transaction_boxed::<_, kit_db::DbError, _>(Cause::event("account.Opened"), |tx| {
                let (module, new) = (&self.module, &new);
                Box::pin(async move {
                    module.linked(tx, new).await.unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
    }

    /// Items as events deliver them.
    pub(crate) async fn seen(&self, id: &str, items: &[Item]) {
        let mut context = self.context();
        context
            .transaction_boxed::<_, kit_db::DbError, _>(Cause::event("account.Seen"), |tx| {
                let module = &self.module;
                Box::pin(async move {
                    module
                        .seen(tx, AccountKind::Wallet, id, items)
                        .await
                        .unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
    }

    /// What the core reports for the person.
    pub(crate) fn bank_core(&self) {
        let account = |reference: &str, number: &str| CoreAccount {
            reference: reference.to_owned(),
            number: number.to_owned(),
            currency: Currency::parse("XAF").unwrap(),
            open: true,
        };
        let mut fakes = self.fakes.state();
        fakes.core = vec![account("core-1", NUMBER), account("core-2", SECOND_NUMBER)];
        for reference in ["core-1", "core-2"] {
            let value = reading("XAF", 9900, 10_000);
            fakes.balances.insert(reference.to_owned(), value);
        }
    }

    /// The number that a query of the administrator gives.
    pub(crate) fn number(&self, question: &str) -> usize {
        self.db.ask(question).parse().unwrap()
    }

    /// How many events of a kind are waiting.
    pub(crate) fn events(&self, name: &str) -> usize {
        self.number(&format!(
            "SELECT count(*) FROM accounts.kit_outbox WHERE kind LIKE '%.{name}.%'"
        ))
    }

    /// The status of a source as an event of `second` seconds after [`NOW`] minus a minute says.
    pub(crate) async fn status(
        &self,
        kind: AccountKind,
        id: &str,
        word: Option<&str>,
        second: i64,
    ) {
        let at = Instant::from_unix_millis(at(NOW).unix_millis() - 60_000 + second * 1000);
        let at = at.unwrap();
        let mut context = self.context();
        context
            .transaction_boxed::<_, kit_db::DbError, _>(Cause::event("account.Status"), |tx| {
                let module = &self.module;
                Box::pin(async move {
                    module.source_status(tx, kind, id, word, at).await.unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
    }

    /// A relation that ended, as its event says.
    pub(crate) async fn ended(&self, relation: &str) {
        let relation = entity(relation);
        let mut context = self.context();
        context
            .transaction_boxed::<_, kit_db::DbError, _>(Cause::event("party.Ended"), |tx| {
                let (module, relation) = (&self.module, &relation);
                Box::pin(async move {
                    module.relation_ended(tx, relation).await.unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
    }

    /// What `movement` says of the movement that ends in `end`.
    pub(crate) fn moves(&self, end: u8, state: AccountEntryState) {
        let value = movement(end, state);
        self.fakes
            .state()
            .movements
            .insert(value.id.to_string(), value);
    }

    /// A wallet of the person with a balance.
    pub(crate) async fn wallet(&self) {
        self.linked(PERSON, WALLET, AccountKind::Wallet, "XAF")
            .await;
        let value = reading("XAF", 9900, 10_000);
        self.fakes.state().balances.insert(WALLET.to_owned(), value);
    }

    pub(crate) async fn list(&self, hidden: bool) -> ListResponse {
        let request = ListRequest {
            include_hidden: hidden,
            page_size: None,
            page_token: None,
        };
        let admitted = ask::<op::List>(Caller::Customer);
        let mut context = self.context();
        let answer = self.module.list(&mut context, &admitted, request).await;
        answer.unwrap()
    }

    pub(crate) async fn get(&self, id: &str) -> Result<GetResponse, String> {
        let request = GetRequest {
            account_id: entity(id),
        };
        let admitted = ask::<op::Get>(Caller::Customer);
        let mut context = self.context();
        let answer = self.module.get(&mut context, &admitted, request).await;
        answer.map_err(refusal)
    }
}

/// The code of a refusal.
pub(crate) fn refusal(refused: impl Into<Halted>) -> String {
    match refused.into() {
        Halted::Refused(refused) => refused.failure.code().to_string(),
        Halted::Unknown(_) => "unknown".to_owned(),
    }
}

/// Why a change did not happen.
pub(crate) struct Failed(pub(crate) String);

impl From<kit_db::DbError> for Failed {
    fn from(error: kit_db::DbError) -> Self {
        Self(format!("database: {error:?}"))
    }
}

/// An operation that writes, in a transaction of its own; a refusal gives its code.
macro_rules! change {
    ($world:expr, $method:ident, $admitted:expr, $request:expr) => {{
        let (module, admitted, request) = (&$world.module, $admitted, $request);
        let mut context = $world.context();
        context
            .transaction_boxed::<_, crate::world::Failed, _>(
                kit_db::Cause::operation("account.Test"),
                |tx| {
                    let (admitted, request) = (&admitted, request.clone());
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, request).await;
                        done.map_err(|r| crate::world::Failed(crate::world::refusal(r)))
                    })
                },
            )
            .await
            .map_err(|failed| failed.0)
    }};
}
pub(crate) use change;

/// A call of the person with a key of its own.
pub(crate) fn keyed_call<O: Declared>(caller: Caller, number: u32) -> Admitted<O> {
    let call = Ask::new(O::OPERATION, caller).unwrap().call().unwrap();
    let key = format!("01890a5d-ac96-774b-bcce-b302{number:08}");
    Admitted::check(&call.with_key(UuidText::parse(&key).unwrap())).unwrap()
}

pub(crate) fn ask<O: Declared>(caller: Caller) -> Admitted<O> {
    kit_contract::testing::admitted::<O>(caller).unwrap()
}

/// Another person than the one of the samples.
pub(crate) fn stranger<O: Declared>() -> Admitted<O> {
    let call = Ask::new(O::OPERATION, Caller::Customer)
        .unwrap()
        .another()
        .call();
    Admitted::check(&call.unwrap()).unwrap()
}
