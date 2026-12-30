// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stop orders on the side that obeys them (PRF-010, SAF-033, SAF-035). A part believes only a
//! statement of the watch for its own cell, lifts only with two staff signatures that it checks
//! itself, and holds the whole cell while an order is missing. Orders only say what a part may
//! do: nothing of its work is touched, so that after a lift everything goes on.

use std::collections::{BTreeMap, BTreeSet};

use proofs::{
    CellId, Env, Expected, Instant, Keys, LiftProof, RegisterEntry, Scope, ServiceLevel, Statement,
    Stop, StopAction, Text, Tolerance, Word as _,
};

/// Checks a signature of a staff person who may lift, against the part's own copy of the keys.
pub trait LiftKeys {
    /// Whether this person has the right and has signed these bytes.
    fn signed(&self, staff: &str, content: &[u8], signature: &[u8]) -> bool;
}

/// The two signatures that travel beside a lift.
#[derive(Clone, PartialEq, Eq)]
pub struct LiftSigned {
    /// Number of the order that is ended.
    pub of: u64,
    /// Staff person and signature, two times.
    pub signers: [(String, Vec<u8>); 2],
}

/// An order as the watch hands it out.
#[derive(Clone, PartialEq, Eq)]
pub struct Served {
    /// The statement `wallet-stop`.
    pub statement: String,
    /// With a lift, and only there.
    pub lift: Option<LiftSigned>,
}

/// What both staff sign: `lift <order> <scope> <cell>`, and for the cell
/// `level <order> <level> <cell>`, the level that holds afterwards.
#[must_use]
pub fn lift_content(of: u64, scope: &Scope, level: Option<ServiceLevel>, cell: &CellId) -> String {
    let (of, cell) = (of.write(), cell.write());
    match level {
        Some(level) => format!("level {of} {} {cell}", level.write()),
        None => format!("lift {of} {} {cell}", scope.write()),
    }
}

/// Why an order is not obeyed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OrderError {
    /// Not a statement of the watch for this cell and time.
    Refused,
    /// A lift without two good signatures of two staff, or with a proof that is not checked
    /// here. What is stopped stays stopped.
    NotLifted,
    /// Another order under a number that was read: somebody lies. The cell is held from now on.
    Conflict,
}

impl core::fmt::Display for OrderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for OrderError {}

/// Who the orders come from and whom they are for.
pub struct Source {
    /// Identity of the watch.
    pub issuer: Text,
    /// Identity of the receiving part.
    pub audience: Text,
    /// The own cell.
    pub cell: CellId,
    /// The environment.
    pub env: Env,
    /// The keys of the watch.
    pub keys: Keys,
}

/// What holds a scope. The reason of a stop of a person decides (W-0026 point 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// No order.
    No,
    /// Only stops of a person that the person has asked for: money and changes stay refused,
    /// reading, reports and sign-in stay open (trust.md §4.1, §4.3).
    Own,
    /// Another or an unknown reason, a gap or a conflict: everything is refused (`IDN-124/a`).
    Full,
}

/// Whether a restriction is the stop that a person has set on the own account (proofs.md §10).
fn own_stop(scope: &Scope, reason: &str) -> bool {
    matches!(scope, Scope::Party(_)) && reason == "own_stop"
}

#[derive(Clone, Copy)]
struct Standing {
    until: Option<Instant>,
    level: Option<ServiceLevel>,
    own: bool,
}

impl Standing {
    fn holds(self, now: Instant) -> bool {
        self.until.is_none_or(|until| now < until)
    }
}

/// The orders that a part obeys. A part keeps every [`Served`] it took with the time, and gives
/// them to a new receiver with those times after a restart.
pub struct Receiver<K> {
    source: Source,
    staff: K,
    /// Longest time without word of the watch before the part goes to its safe level, in ms.
    contact: u64,
    /// Every order up to this number is read.
    read: u64,
    ahead: BTreeSet<u64>,
    /// The highest number that the watch has named.
    named: u64,
    seen: BTreeMap<u64, String>,
    standing: BTreeMap<String, BTreeMap<u64, Standing>>,
    ended: BTreeSet<(String, u64)>,
    /// Orders for the cell up to this number are replaced by a level that staff have signed.
    cell_ended: u64,
    heard: Option<Instant>,
    conflict: bool,
}

const CELL: &str = "cell";

impl<K: LiftKeys> Receiver<K> {
    /// A receiver that has read nothing. Until the watch is heard it is at the level `safe`.
    pub fn new(source: Source, staff: K, contact_limit: u64) -> Self {
        Self {
            source,
            staff,
            contact: contact_limit,
            read: 0,
            ahead: BTreeSet::new(),
            named: 0,
            seen: BTreeMap::new(),
            standing: BTreeMap::new(),
            ended: BTreeSet::new(),
            cell_ended: 0,
            heard: None,
            conflict: false,
        }
    }

    /// The watch has answered on the part's own connection to it and names its last order.
    pub fn heard(&mut self, last: u64, now: Instant) {
        self.named = self.named.max(last);
        self.heard = Some(now);
    }

    /// The first number that is missing, from which the part asks again.
    #[must_use]
    pub const fn read_up_to(&self) -> u64 {
        self.read
    }

    fn check(&self, text: &str, now: Instant) -> Result<(u64, Stop), OrderError> {
        let source = &self.source;
        let expected = Expected {
            issuer: source.issuer.as_str(),
            audience: source.audience.as_str(),
            cell: &source.cell,
            env: source.env,
            now,
            tolerance: Tolerance::from_millis(5_000).map_err(|_| OrderError::Refused)?,
        };
        let checked = Statement::received(text.to_owned())
            .check::<Stop>(&expected, &source.keys, RegisterEntry::entered)
            .map_err(|_| OrderError::Refused)?;
        let body = checked.body();
        Ok((body.n, body.clone()))
    }

    /// Obeys an order at once and returns its number, to be confirmed to the watch. An order
    /// that comes before an earlier one acts too, and the whole cell is held until the gap is
    /// read; an earlier order never replaces a later one.
    ///
    /// # Errors
    /// [`OrderError`]; only [`OrderError::Conflict`] changes what the part may do.
    pub fn receive(&mut self, served: &Served, now: Instant) -> Result<u64, OrderError> {
        let (n, order) = self.check(&served.statement, now)?;
        if n == 0 {
            return Err(OrderError::Refused);
        }
        let (scope, level, lifts) = match &order.action {
            StopAction::Restrict(r) => (&r.scope, r.level, false),
            StopAction::Lift(l) => {
                if l.needs != LiftProof::TwoStaff {
                    return Err(OrderError::NotLifted);
                }
                (&l.scope, l.level, true)
            }
        };
        let reason = order.reason.as_str();
        let own = !lifts && own_stop(scope, reason);
        let level_said = level.map(|l| l.write());
        let said = format!("{lifts} {} {level_said:?} {reason}", scope.write());
        if let Some(before) = self.seen.get(&n) {
            if *before != said {
                self.conflict = true;
                return Err(OrderError::Conflict);
            }
            return Ok(n);
        }
        if lifts {
            self.lift(n, scope, level, served.lift.as_ref())?;
        } else {
            self.restrict(
                n,
                scope.write(),
                Standing {
                    until: order.until,
                    level,
                    own,
                },
            );
        }
        self.seen.insert(n, said);
        self.ahead.insert(n);
        while let Some(next) = self.read.checked_add(1).filter(|n| self.ahead.remove(n)) {
            self.read = next;
        }
        Ok(n)
    }

    fn restrict(&mut self, n: u64, scope: String, standing: Standing) {
        let replaced = scope == CELL && n <= self.cell_ended;
        if !replaced && !self.ended.contains(&(scope.clone(), n)) {
            self.standing.entry(scope).or_default().insert(n, standing);
        }
    }

    fn lift(
        &mut self,
        n: u64,
        scope: &Scope,
        level: Option<ServiceLevel>,
        proof: Option<&LiftSigned>,
    ) -> Result<(), OrderError> {
        let proof = proof.ok_or(OrderError::NotLifted)?;
        let content = lift_content(proof.of, scope, level, &self.source.cell);
        let [first, second] = &proof.signers;
        let good = |(staff, signature): &(String, Vec<u8>)| {
            self.staff.signed(staff, content.as_bytes(), signature)
        };
        if proof.of >= n || first.0 == second.0 || !good(first) || !good(second) {
            return Err(OrderError::NotLifted);
        }
        let scope = scope.write();
        if let Some(level) = level {
            // The signed level replaces the orders for the cell up to the one that is named.
            self.cell_ended = self.cell_ended.max(proof.of);
            let entries = self.standing.entry(scope).or_default();
            entries.retain(|number, _| *number > proof.of);
            let standing = Standing {
                until: None,
                level: Some(level),
                own: false,
            };
            entries.insert(n, standing);
        } else {
            if let Some(entries) = self.standing.get_mut(&scope) {
                entries.remove(&proof.of);
            }
            self.ended.insert((scope, proof.of));
        }
        Ok(())
    }

    /// Whether an order is missing or two disagree: then nothing may be done.
    #[must_use]
    pub fn holds_the_cell(&self) -> bool {
        self.conflict || !self.ahead.is_empty() || self.named > self.read
    }

    /// The service level of the cell as this part obeys it.
    #[must_use]
    pub fn level(&self, now: Instant) -> ServiceLevel {
        if self.holds_the_cell() {
            return ServiceLevel::Closed;
        }
        let silent = self
            .heard
            .and_then(|heard| now.since(heard))
            .is_none_or(|age| age > self.contact);
        let floor = if silent {
            ServiceLevel::Safe
        } else {
            ServiceLevel::Normal
        };
        let ordered = self
            .standing
            .get(CELL)
            .into_iter()
            .flat_map(BTreeMap::values);
        ordered
            .filter(|s| s.holds(now))
            .filter_map(|s| s.level)
            .fold(floor, |level, other| {
                if level.is_wider_than(other) {
                    other
                } else {
                    level
                }
            })
    }

    /// Whether this scope is stopped. The cell as a whole is judged by [`Receiver::level`].
    #[must_use]
    pub fn stopped(&self, scope: &Scope, now: Instant) -> bool {
        self.holds_the_cell()
            || self
                .standing
                .get(&scope.write())
                .is_some_and(|orders| orders.values().any(|s| s.holds(now)))
    }

    /// How this scope is held: [`Held::Own`] only if every order that stands is an own stop.
    #[must_use]
    pub fn held(&self, scope: &Scope, now: Instant) -> Held {
        if self.holds_the_cell() {
            return Held::Full;
        }
        let orders = self.standing.get(&scope.write()).into_iter();
        let mut standing = orders
            .flat_map(BTreeMap::values)
            .filter(|s| s.holds(now))
            .peekable();
        if standing.peek().is_none() {
            Held::No
        } else if standing.all(|s| s.own) {
            Held::Own
        } else {
            Held::Full
        }
    }
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
