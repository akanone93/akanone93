// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stop orders of the watch as every program obeys them (watch.md §4.7, proofs.md §10,
//! `PRF-010`): asked once a second over the own certificate, checked here, kept in the own
//! database, obeyed and confirmed. Before the first answer of the watch ever, nothing is
//! known, and what is not known is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Effect, Module, Operation};
use kit_errors::Class;
use kit_ids::{Clock as _, SystemClock};
use kit_request::{Home, Part};
use proofs::{
    Algorithm, Expected, Instant, Key, Keys, RegisterEntry, Scope, ServiceLevel, Statement, Stop,
    StopAction, Text, Tolerance, Word as _,
};
pub use wallet_receiver::Held;
use wallet_receiver::{LiftKeys, Receiver, Served, Source};

use crate::part::hex;
use crate::stopped::open_while_stopped;

/// After this time without an answer the watch counts as not reachable: `watch.silentPart`.
const CONTACT_MS: u64 = 10_000;
/// The modules whose changes are neither a sign-in nor money; before the first answer of the
/// watch only they and reading go on. Every other module waits.
const NEITHER_SIGN_IN_NOR_MONEY: [&str; 4] = ["config", "message", "report", "risk"];

/// The changes that stay open while the settings are older than `CFG-012` allows, because an
/// action that only stops must work then as well (`OPS-036`): the view from which it is started,
/// and its start. The module refuses every other action of the second one itself.
const STOPS_ON_OLD_SETTINGS: [&str; 2] = ["ops.OpenCustomer", "ops.PrepareAction"];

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
    /// Whether the values of the institution are known to be the newest (`CFG-012`).
    current: OnceLock<Current>,
}

/// Says whether what a program goes by is current.
pub type Current = Arc<dyn Fn() -> bool + Send + Sync>;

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
        Self {
            state,
            current: OnceLock::new(),
        }
    }

    /// From now on this program changes nothing while `current` says no.
    pub(crate) fn while_current(&self, current: Current) {
        // The first one stays: nothing takes a condition away.
        drop(self.current.set(current));
    }

    fn outdated(&self) -> bool {
        self.current.get().is_some_and(|current| !current())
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

    /// How this scope is held, by the reason of its orders (W-0026 point 2); `None` while the
    /// watch has never answered.
    #[must_use]
    pub fn held(&self, scope: &Scope) -> Option<Held> {
        let now = now()?;
        Some(self.known()?.receiver.held(scope, now))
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

    /// Whether the jobs of a module rest: while a stop order holds the module or its part,
    /// while the cell changes nothing, and before anybody has said that neither is so.
    #[must_use]
    pub fn rests(&self, module: Module) -> bool {
        let Some(level) = self.level() else {
            return !NEITHER_SIGN_IN_NOR_MONEY.contains(&module.package());
        };
        let part = Part::home(module).map(|part| format!("part:{}", part.name()));
        let held = [part, Some(format!("module:{}", module.name()))];
        let free = held.into_iter().flatten().all(|scope| {
            let scope = Scope::read(&scope).ok();
            scope.and_then(|scope| self.held(&scope)) == Some(Held::No)
        });
        matches!(level, ServiceLevel::Closed | ServiceLevel::ReadOnly) || !free || self.outdated()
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
        let stops = STOPS_ON_OLD_SETTINGS.contains(&operation.full_name);
        if changes && !stops && self.outdated() {
            return Some(Class::Unavailable);
        }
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
        let held = |scope: &str| {
            let scope = Scope::read(scope).ok();
            scope.and_then(|scope| self.held(&scope))
        };
        // A stop of a person that the person has asked for leaves open what `stopped.rs`
        // says; any other stop of a person refuses every request, reading too (`IDN-124/a`).
        let of_person = party.is_some_and(|party| match held(&format!("party:{party}")) {
            Some(Held::No) => false,
            Some(Held::Own) => !open_while_stopped(operation.full_name, effect),
            Some(Held::Full) | None => true,
        });
        let stopped = of_person || scopes.iter().any(|scope| held(scope) != Some(Held::No));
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

#[path = "orders_read.rs"]
mod read;
pub(crate) use read::Reader;

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
