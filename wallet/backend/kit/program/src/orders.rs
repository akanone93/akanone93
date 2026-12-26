// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stop orders of the watch as every program obeys them (watch.md §4.7, proofs.md §10,
//! `PRF-010`): asked once a second over the own certificate, checked here, kept in the own
//! database, obeyed and confirmed. Before the first answer of the watch ever, nothing is
//! known, and what is not known is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Effect, Operation};
use kit_db::{Cause, Context, Database, DbError, Owner};
use kit_errors::Class;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Clock as _, SystemClock, SystemRandom};
use kit_request::{Home, Part};
use proofs::{
    Algorithm, Expected, Instant, Key, Keys, RegisterEntry, Scope, ServiceLevel, Statement, Stop,
    StopAction, Text, Tolerance, Word as _,
};
use serde_json::Value;
use wallet_receiver::{LiftKeys, LiftSigned, Receiver, Served, Source};

use crate::client::{Request, Target, call};
use crate::part::{context, hex};
use crate::tls::CertificateSource;

/// How often the watch is asked (watch.md §4.7).
const EVERY: Duration = Duration::from_secs(1);
/// The longest wait for one answer.
const ASK: Duration = Duration::from_secs(2);
/// After this time without an answer the watch counts as not reachable: `watch.silentPart`.
const CONTACT_MS: u64 = 10_000;
/// The modules whose changes are neither a sign-in nor money; before the first answer of the
/// watch only they and reading go on. Every other module waits.
const NEITHER_SIGN_IN_NOR_MONEY: [&str; 4] = ["config", "message", "report", "risk"];
/// The service of the watch that serves orders.
const SERVICE: &str = "wallet.watch.v1.Orders";

/// The staff keys that lift, from the file `lifters` of the folder of keys: lines
/// `<staff ID> <130 hex of a point of P-256>`. Without the file nothing can be lifted.
struct Lifters(BTreeMap<String, Vec<u8>>);

impl LiftKeys for Lifters {
    fn signed(&self, staff: &str, content: &[u8], signature: &[u8]) -> bool {
        self.0.get(staff).is_some_and(|public| {
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public)
                .verify(content, signature)
                .is_ok()
        })
    }
}

fn lifters(keys: &Path) -> Lifters {
    let text = std::fs::read_to_string(keys.join("lifters")).unwrap_or_default();
    let entries = text.lines().filter_map(|line| {
        let (staff, public) = line.split_once(' ')?;
        Some((staff.to_owned(), hex(public)?))
    });
    Lifters(entries.collect())
}

/// The key of the watch from the file `watch` of the folder of keys: `<name> <130 hex>`.
fn watch_key(keys: &Path, home: Home) -> Option<Keys> {
    let text = std::fs::read_to_string(keys.join("watch")).ok()?;
    let (name, public) = text.trim_end().split_once(' ')?;
    let key = Key::new::<Stop>(
        Text::read(name).ok()?,
        Algorithm::Es256,
        Text::read(&home.identity(Part::Shared("watch"))).ok()?,
        proofs::CellId::read(&home.cell.to_string()).ok()?,
        home.env,
        &hex(public)?,
    );
    Keys::new(vec![key.ok()?]).ok()
}

struct State {
    receiver: Receiver<Lifters>,
    trusted: Trusted,
    /// Whether the watch has ever answered this program.
    known: bool,
    /// Every scope that an order has named.
    named: BTreeSet<String>,
    last_answer: Option<Instant>,
}

/// What the watch has ordered. The one interface through which every scope is asked.
pub struct Orders {
    state: Option<Mutex<State>>,
}

fn now() -> Option<Instant> {
    let millis = u64::try_from(SystemClock.now().unix_millis()).ok()?;
    Instant::from_millis(millis).ok()
}

impl Orders {
    /// The orders for the program at `home`, with the keys of its folder. Without the key of
    /// the watch nothing is ever known.
    #[must_use]
    pub fn new(home: Home, keys: &Path) -> Self {
        let trusted = || {
            Some(Trusted {
                issuer: Text::read(&home.identity(Part::Shared("watch"))).ok()?,
                audience: Text::read(&home.identity(home.part)).ok()?,
                cell: proofs::CellId::read(&home.cell.to_string()).ok()?,
                env: home.env,
                // Without the key no statement is believed, and a kept one stays missing.
                keys: watch_key(keys, home).or_else(|| Keys::new(Vec::new()).ok())?,
            })
        };
        let state = trusted().zip(trusted()).map(|(own, trusted)| {
            let source = Source {
                issuer: own.issuer,
                audience: own.audience,
                cell: own.cell,
                env: own.env,
                keys: own.keys,
            };
            Mutex::new(State {
                receiver: Receiver::new(source, lifters(keys), CONTACT_MS),
                trusted,
                known: false,
                named: BTreeSet::new(),
                last_answer: None,
            })
        });
        Self { state }
    }

    fn state(&self) -> Option<MutexGuard<'_, State>> {
        let state = self.state.as_ref()?;
        Some(state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn known(&self) -> Option<MutexGuard<'_, State>> {
        self.state().filter(|state| state.known)
    }

    /// Whether this scope is stopped; `None` while the watch has never answered.
    #[must_use]
    pub fn stopped(&self, scope: &Scope) -> Option<bool> {
        let now = now()?;
        Some(self.known()?.receiver.stopped(scope, now))
    }

    /// The service level of the cell; `None` while the watch has never answered.
    #[must_use]
    pub fn level(&self) -> Option<ServiceLevel> {
        let now = now()?;
        Some(self.known()?.receiver.level(now))
    }

    /// The names of the keys that stop orders hold; `None` while the watch has never answered
    /// or an order is missing.
    #[must_use]
    pub fn stopped_keys(&self) -> Option<Vec<String>> {
        let now = now()?;
        let state = self.known()?;
        if state.receiver.holds_the_cell() {
            return None;
        }
        let keys = state.named.iter().filter_map(|named| {
            let scope = Scope::read(named).ok()?;
            let name = named.strip_prefix("key:")?;
            state.receiver.stopped(&scope, now).then(|| name.to_owned())
        });
        Some(keys.collect())
    }

    /// Whether the watch has answered of late (`STF-038`).
    #[must_use]
    pub fn watched(&self) -> bool {
        let Some((state, now)) = self.state().zip(now()) else {
            return false;
        };
        let age = state.last_answer.and_then(|at| now.since(at));
        age.is_some_and(|age| age <= CONTACT_MS)
    }

    /// What an operation of this program by this person is refused with, if it is.
    pub(crate) fn refusal(
        &self,
        home: Home,
        operation: &Operation,
        party: Option<&str>,
    ) -> Option<Class> {
        let effect = operation.effect;
        let module = operation.full_name.split('.').next().unwrap_or_default();
        let changes = effect != Effect::Reads;
        let Some(level) = self.level() else {
            let waits = !NEITHER_SIGN_IN_NOR_MONEY.contains(&module);
            return (changes && waits).then_some(Class::Unavailable);
        };
        if level == ServiceLevel::Closed || (changes && level == ServiceLevel::ReadOnly) {
            return Some(Class::Unavailable);
        }
        let mut scopes = vec![format!("part:{}", home.part.name())];
        if let Part::Own(_, module) = home.part {
            scopes.push(format!("module:{}", module.name()));
        }
        scopes.extend(party.map(|party| format!("party:{party}")));
        let stopped = scopes.iter().any(|scope| {
            let scope = Scope::read(scope).ok();
            scope.and_then(|scope| self.stopped(&scope)) != Some(false)
        });
        stopped.then_some(Class::PermissionDenied)
    }

    /// Obeys one order; its number if it is obeyed.
    fn obey(&self, served: &Served, at: Instant) -> Option<u64> {
        let mut state = self.state()?;
        let n = state.receiver.receive(served, at).ok()?;
        if let Some(scope) = state.trusted.scope(&served.statement, at) {
            state.named.insert(scope);
        }
        Some(n)
    }

    fn heard(&self, last: u64, at: Instant, answered: bool) {
        if let Some(mut state) = self.state() {
            state.receiver.heard(last, at);
            state.known = true;
            if answered {
                state.last_answer = Some(at);
            }
        }
    }
}

/// Who the statements of this program come from, to read what a taken order names.
struct Trusted {
    issuer: Text,
    audience: Text,
    cell: proofs::CellId,
    env: proofs::Env,
    keys: Keys,
}

impl Trusted {
    /// The scope that a statement of the watch names.
    fn scope(&self, statement: &str, at: Instant) -> Option<String> {
        let expected = Expected {
            issuer: self.issuer.as_str(),
            audience: self.audience.as_str(),
            cell: &self.cell,
            env: self.env,
            now: at,
            tolerance: Tolerance::from_millis(5_000).ok()?,
        };
        let checked = Statement::received(statement.to_owned())
            .check::<Stop>(&expected, &self.keys, RegisterEntry::entered)
            .ok()?;
        Some(match &checked.body().action {
            StopAction::Restrict(order) => order.scope.write(),
            StopAction::Lift(lift) => lift.scope.write(),
        })
    }
}

type Row = (
    i64,
    String,
    i64,
    Option<i64>,
    Option<String>,
    Option<Vec<u8>>,
    Option<String>,
    Option<Vec<u8>>,
);

kit_db::shared_queries! {
    list = order_checks;
    write KeepOrder = "queries/keep_order.sql": (
        i64, &'a str, i64, Option<i64>, Option<&'a str>, Option<&'a [u8]>, Option<&'a str>,
        Option<&'a [u8]>
    ) -> ();
    read KeptOrders = "queries/kept_orders.sql": () -> (
        i64, String, i64, Option<i64>, Option<String>, Option<Vec<u8>>, Option<String>,
        Option<Vec<u8>>
    );
    write KeepHeard = "queries/keep_heard.sql": (i64) -> ();
    read Heard = "queries/heard.sql": () -> (i64);
}

fn kept(row: Row) -> Option<(Served, Instant)> {
    let (_, statement, taken, of, first, first_signature, second, second_signature) = row;
    let lift = match of {
        Some(of) => Some(LiftSigned {
            of: u64::try_from(of).ok()?,
            signers: [(first?, first_signature?), (second?, second_signature?)],
        }),
        None => None,
    };
    let at = Instant::from_millis(u64::try_from(taken).ok()?).ok()?;
    Some((Served { statement, lift }, at))
}

fn signature(value: &Value, name: &str) -> Option<Vec<u8>> {
    hex(value.get(name)?.as_str()?)
}

fn served(value: &Value) -> Option<Served> {
    let text = |name: &str| value.get(name)?.as_str().map(str::to_owned);
    let lift = match value.get("of") {
        Some(of) => Some(LiftSigned {
            of: of.as_u64()?,
            signers: [
                (text("first")?, signature(value, "firstSignature")?),
                (text("second")?, signature(value, "secondSignature")?),
            ],
        }),
        None => None,
    };
    Some(Served {
        statement: text("statement")?,
        lift,
    })
}

/// The answer of the watch: its last number and the orders.
fn answer(body: &[u8]) -> Option<(u64, Vec<Served>)> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let last = value.get("last")?.as_u64()?;
    let orders = value.get("orders")?.as_array()?;
    Some((last, orders.iter().map(served).collect::<Option<_>>()?))
}

/// Where the reader of orders works.
pub(crate) struct Reader<M> {
    pub(crate) orders: Arc<Orders>,
    pub(crate) module: std::marker::PhantomData<M>,
    pub(crate) database: Database,
    pub(crate) home: Home,
    pub(crate) source: Arc<dyn CertificateSource>,
    /// Without it, only what was kept is obeyed.
    pub(crate) watch: Option<SocketAddr>,
    pub(crate) boundaries: Boundaries,
}

impl<M: Owner> Reader<M> {
    fn context(&self) -> Option<Context> {
        context(&self.database, &SystemRandom, "program")
    }

    /// Takes up what was kept before the program started.
    async fn replay(&self) -> Option<()> {
        let mut ctx = self.context()?;
        let (rows, named) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<KeptOrders<M>>(()).await?;
                    let named = rx.optional::<Heard<M>>(()).await?;
                    Ok::<_, DbError>((rows, named))
                })
            })
            .await
            .ok()?;
        // A kept order that is not obeyed again is missing, and then everything is held.
        let highest = rows
            .iter()
            .filter_map(|row| u64::try_from(row.0).ok())
            .max();
        for row in rows {
            let (served, at) = kept(row)?;
            self.orders.obey(&served, at);
        }
        if let Some((named,)) = named {
            let start = Instant::from_millis(0).ok()?;
            let named = u64::try_from(named).ok()?.max(highest.unwrap_or(0));
            self.orders.heard(named, start, false);
        }
        Some(())
    }

    async fn post(&self, operation: &str, body: &str) -> Option<Vec<u8>> {
        let target = Target {
            part: Part::Shared("watch"),
            address: self.watch?,
            service: SERVICE,
            boundaries: self.boundaries.clone(),
        };
        let request = Request {
            operation,
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time: ASK,
            headers: &[],
        };
        let time = Arc::new(SystemClock);
        let answer = call(self.source.clone(), self.home, &target, request, time).await;
        let answer = answer.ok().filter(|answer| answer.status == 200)?;
        Some(answer.body)
    }

    async fn keep(&self, n: u64, served: &Served, at: Instant) -> Option<()> {
        let n = i64::try_from(n).ok()?;
        let taken = i64::try_from(at.as_millis()).ok()?;
        let lift = served.lift.as_ref();
        let of = lift.and_then(|lift| i64::try_from(lift.of).ok());
        let [first, second] = match lift {
            Some(lift) => lift.signers.each_ref().map(Some),
            None => [None, None],
        };
        let statement = served.statement.clone();
        let first = first.cloned();
        let second = second.cloned();
        let mut ctx = self.context()?;
        self.boundaries.step_boundary(Boundary::new(
            "program.Orders",
            "keep",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("kit.KeepOrder"), |tx| {
            let (statement, first, second) = (statement.clone(), first.clone(), second.clone());
            Box::pin(async move {
                tx.run::<KeepOrder<M>>((
                    n,
                    &statement,
                    taken,
                    of,
                    first.as_ref().map(|one| one.0.as_str()),
                    first.as_ref().map(|one| one.1.as_slice()),
                    second.as_ref().map(|one| one.0.as_str()),
                    second.as_ref().map(|one| one.1.as_slice()),
                ))
                .await
            })
        })
        .await
        .ok()
        .map(drop)
    }

    async fn keep_heard(&self, last: u64) -> Option<()> {
        let last = i64::try_from(last).ok()?;
        let mut ctx = self.context()?;
        self.boundaries.step_boundary(Boundary::new(
            "program.Orders",
            "heard",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("kit.KeepHeard"), |tx| {
            Box::pin(async move { tx.run::<KeepHeard<M>>((last,)).await })
        })
        .await
        .ok()
        .map(drop)
    }

    /// Asks once, obeys, keeps and confirms. `confirmed` is the number up to which every order
    /// is kept and the watch knows it.
    async fn round(&self, confirmed: &mut u64) -> Option<()> {
        let body = format!("{{\"after\":{confirmed}}}");
        let (last, orders) = answer(&self.post("Orders", &body).await?)?;
        let at = now()?;
        let mut complete = true;
        for served in &orders {
            // Obeyed first: keeping may fail, and then the order is asked for again.
            let Some(n) = self.orders.obey(served, at) else {
                complete = false;
                continue;
            };
            let done = async {
                self.keep(n, served, at).await?;
                self.boundaries.step_boundary(Boundary::new(
                    "program.Orders",
                    "confirm",
                    Moment::BeforeSending,
                ));
                self.post("Confirm", &format!("{{\"n\":{n}}}")).await
            };
            complete &= done.await.is_some();
            if complete && confirmed.checked_add(1) == Some(n) {
                *confirmed = n;
            }
        }
        self.keep_heard(last).await?;
        self.orders.heard(last, at, true);
        Some(())
    }

    /// Runs until the task is dropped. An answer that cannot be had changes nothing.
    pub(crate) async fn follow(self) {
        while self.replay().await.is_none() {
            tokio::time::sleep(EVERY).await;
        }
        let mut confirmed = 0;
        loop {
            self.round(&mut confirmed).await;
            tokio::time::sleep(EVERY).await;
        }
    }
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
