// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on a database of its own, called as the request layer calls it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Declared, Module, Reading, Refusal, Value, Wire};
use kit_db::{Context, Database, DbError, Tx, Work};
use kit_ids::{FixedClock, Instant, PartyId, SeededRandom};
use kit_testdb::TestDb;
use parties::keys::{DataKey, KeyFuture, KeyKind, KeyService, LocalKeys};
use parties::{Outbox, Parties, PartyApi, PartyError, PartyEvent, Settings, op};
use zeroize::Zeroizing;

pub(crate) const LOOKUP: [u8; 32] = [42; 32];

/// Events in the order in which they were written.
#[derive(Default)]
pub(crate) struct Events(pub(crate) Mutex<Vec<(String, PartyEvent)>>);

impl Outbox for Events {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        subject: String,
        event: PartyEvent,
    ) -> Work<'t, (), DbError> {
        self.0.lock().unwrap().push((subject, event));
        Box::pin(async { Ok(()) })
    }
}

/// A key service that never answers.
pub(crate) struct Stalled;

impl KeyService for Stalled {
    fn version(&self) -> i32 {
        1
    }
    fn create(&self, _: PartyId, _: KeyKind) -> KeyFuture<'_, (DataKey, Vec<u8>)> {
        Box::pin(std::future::pending())
    }
    fn open<'a>(&'a self, _: PartyId, _: KeyKind, _: &'a [u8]) -> KeyFuture<'a, DataKey> {
        Box::pin(std::future::pending())
    }
    fn rewrap<'a>(&'a self, _: PartyId, _: KeyKind, _: &'a [u8]) -> KeyFuture<'a, Vec<u8>> {
        Box::pin(std::future::pending())
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) database: Database,
    pub(crate) parties: Parties,
    pub(crate) events: Arc<Events>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: Arc<SeededRandom>,
}

pub(crate) fn request<R: Wire>(json: Value) -> R {
    R::decode(json, Reading::REQUEST).unwrap()
}

/// A call of the given kind of caller, as the declaration admits it.
pub(crate) fn admitted<O: Declared>(
    caller: Caller,
    module: Module,
    shown: Option<&[Approval]>,
) -> Option<Admitted<O>> {
    let operation = O::OPERATION;
    let access = operation.access.iter().find(|a| a.caller == caller)?;
    let mut ask = Ask::by(operation, access);
    if caller == Caller::System {
        ask = ask.from_module(module);
    }
    if let Some(shown) = shown {
        ask = ask.showing(shown);
    }
    Admitted::check(&ask.call()?).ok()
}

pub(crate) fn system<O: Declared>() -> Admitted<O> {
    admitted(Caller::System, Module::Onboarding, None).unwrap()
}

/// What the module answered, or the text of why it did not.
pub(crate) fn told<T>(answer: Result<T, Refusal<PartyError>>) -> Result<T, String> {
    answer.map_err(|refusal| match refusal {
        Refusal::Module(error) => error.to_string(),
        Refusal::Passed(refused) => format!("{refused:?}"),
    })
}

macro_rules! write {
    ($world:expr, $method:ident, $admitted:expr, $json:expr) => {{
        let admitted = $admitted;
        let body = $json;
        $world
            .context()
            .transaction(kit_db::Cause::operation("party.Test"), async |tx| {
                let answer = $world
                    .parties
                    .$method(tx, &admitted, crate::world::request(body.clone()))
                    .await;
                Ok::<_, kit_db::DbError>(crate::world::told(answer))
            })
            .await
            .unwrap()
    }};
}
pub(crate) use write;

impl World {
    pub(crate) async fn new() -> Self {
        Self::with(Settings::default(), None, 10_000).await
    }

    pub(crate) async fn with(
        settings: Settings,
        keys: Option<Arc<dyn KeyService>>,
        rate: u32,
    ) -> Self {
        let db = TestDb::new(parties::MIGRATIONS).await;
        let database = db.open("people", kit_testdb::LIMITS);
        let start = Instant::parse("2026-03-10T09:00:00.000Z").unwrap();
        let clock = Arc::new(FixedClock::new(start));
        let random = Arc::new(SeededRandom::new(7));
        let events = Arc::new(Events::default());
        let keys = keys.unwrap_or_else(|| local(&[1], &clock, &random, rate));
        let parties = Parties::new(
            clock.clone(),
            random.clone(),
            keys,
            &LOOKUP,
            settings,
            events.clone(),
        );
        Self {
            db,
            database,
            parties,
            events,
            clock,
            random,
        }
    }

    /// The same database with another key service and another memory of keys.
    pub(crate) fn again(&self, keys: Arc<dyn KeyService>, timeout: Duration) -> Parties {
        let settings = Settings {
            key_timeout: timeout,
            ..Settings::default()
        };
        Parties::new(
            self.clock.clone(),
            self.random.clone(),
            keys,
            &LOOKUP,
            settings,
            self.events.clone(),
        )
    }

    pub(crate) fn context(&self) -> Context {
        kit_testdb::context(&self.database, "person")
    }

    pub(crate) fn sql(&self, statement: &str) -> String {
        self.db.ask(statement)
    }

    /// A statement of somebody who holds the database and has put the guard of causes aside.
    pub(crate) fn forced(&self, statement: &str) -> Result<String, String> {
        let aside = ["party", "name"].map(|table| {
            format!(
                "ALTER TABLE party.{table} DISABLE TRIGGER kit_z_cause, \
                 DISABLE TRIGGER kit_changed, DISABLE TRIGGER kit_removed"
            )
        });
        self.db.psql("postgres", &[&aside[0], &aside[1], statement])
    }

    pub(crate) async fn person(
        &self,
        given: &str,
        family: &str,
        born: &str,
    ) -> Result<String, String> {
        let body = kit_contract::Value::from_iter([
            ("kind", Value::from("PARTY_KIND_PERSON")),
            ("dateOfBirth", Value::from(born)),
            (
                "names",
                Value::from(vec![Value::from_iter([
                    ("script", "PARTY_NAME_SCRIPT_LATIN"),
                    ("given", given),
                    ("family", family),
                ])]),
            ),
        ]);
        let answer = write!(self, create, system::<op::Create>(), body);
        answer.map(|made| made.party_id.to_string())
    }

    pub(crate) async fn status(
        &self,
        party: &str,
        state: &str,
        reason: &str,
    ) -> Result<String, String> {
        let body = Value::from_iter([
            ("partyId", Value::from(party)),
            ("state", Value::from(format!("PARTY_STATE_{state}"))),
            ("reasonCode", Value::from(reason)),
            ("source", Value::from("PARTY_RESTRICTION_SOURCE_RISK")),
        ]);
        let answer = write!(self, set_status, system::<op::SetStatus>(), body);
        answer.map(|set| set.state.code().to_owned())
    }

    pub(crate) async fn erase(&self, party: &str) -> Result<(), String> {
        let body = Value::from_iter([("partyId", party)]);
        write!(self, erase, system::<op::Erase>(), body).map(|_| ())
    }

    /// The IDs that a search by name and date of birth returns.
    pub(crate) async fn search(
        &self,
        parties: &Parties,
        parts: &[&str],
        born: Option<&str>,
    ) -> Result<Vec<(String, String)>, String> {
        let mut body = vec![
            ("nameParts", Value::from(parts.to_vec())),
            ("reasonCode", Value::from("support_case")),
        ];
        body.extend(born.map(|b| ("dateOfBirth", Value::from(b))));
        let admitted = admitted::<op::SearchByName>(Caller::Staff, Module::Support, None).unwrap();
        let body = request(Value::from_iter(body));
        let answer = parties
            .search_by_name(&mut self.context(), &admitted, body)
            .await;
        told(answer).map(|found| {
            let masked = |m: &parties::PartyMatch| {
                let name = m.display_name.as_ref().unwrap();
                let shown = name.reveal_for(&Shown).clone();
                (m.party_id.to_string(), shown)
            };
            found.matches.iter().map(masked).collect()
        })
    }
}

struct Shown;

/// The text of a personal value, for assertions.
pub(crate) fn text(value: &kit_contract::PersonalText) -> String {
    value.reveal_for(&Shown).clone()
}

impl kit_class::Purpose for Shown {
    fn name(&self) -> &'static str {
        "test.read"
    }
}

pub(crate) fn local(
    versions: &[i32],
    clock: &Arc<FixedClock>,
    random: &Arc<SeededRandom>,
    rate: u32,
) -> Arc<dyn KeyService> {
    let masters: BTreeMap<_, _> = versions
        .iter()
        .map(|v| (*v, Zeroizing::new([u8::try_from(*v).unwrap(); 32])))
        .collect();
    Arc::new(LocalKeys::new(
        masters,
        clock.clone(),
        random.clone(),
        rate,
        rate,
    ))
}
