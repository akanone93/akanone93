// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The state of the model and one step of it.

use std::collections::BTreeMap;

use crate::{Answer, Op, Side, Who};

const DAY_MS: i64 = 86_400_000;

/// What does not change in a run.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Setup {
    /// The owner of each wallet; persons are numbers.
    pub owners: Vec<usize>,
    /// The number of persons.
    pub persons: usize,
    /// The clock at the start, in milliseconds since 1970.
    pub start_ms: i64,
    /// The offset of the business zone from UTC.
    pub offset_ms: i64,
    /// `movement.quoteLifetime`.
    pub quote_ms: i64,
    /// `movement.duplicateWindow`.
    pub window_ms: i64,
    /// The fee at the start.
    pub fee: i64,
    /// The limit of a day at the start.
    pub daily: i64,
}

/// A quote that was given.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Quote {
    /// Wallet that pays.
    pub from: usize,
    /// Wallet that gets.
    pub to: usize,
    /// Amount.
    pub units: i64,
    /// Fee.
    pub fee: i64,
    /// Tax on the fee.
    pub tax: i64,
    /// End of its life; also the end for a second person.
    pub expires: i64,
    /// Whether a second person must approve.
    pub second: bool,
    /// Whether a movement used it.
    pub used: bool,
}

/// A movement.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Mov {
    /// Its quote.
    pub quote: u32,
    /// Its state.
    pub state: &'static str,
    /// Why it was refused.
    pub reason: Option<String>,
    /// When it was stored.
    pub created: i64,
}

/// The model.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Model {
    /// The setup.
    pub setup: Setup,
    /// The clock.
    pub now: i64,
    /// Balance of each wallet.
    pub balances: Vec<i64>,
    /// What came in from the institution.
    pub funded: i64,
    /// Fees taken.
    pub fees: i64,
    /// Taxes taken.
    pub taxes: i64,
    /// The fee of new quotes.
    pub fee: i64,
    /// The limit of a day.
    pub daily: i64,
    /// Whether screening clears.
    pub clear: bool,
    /// Blocked sides.
    pub blocked: BTreeMap<usize, Side>,
    /// Quotes by number.
    pub quotes: BTreeMap<u32, Quote>,
    /// Movements by the key that made them.
    pub movements: BTreeMap<u32, Mov>,
}

/// 15 % of a fee, half to even (types.md §1).
const fn tax_of(fee: i64) -> i64 {
    let parts = fee.saturating_mul(15);
    let (whole, rest) = (parts.div_euclid(100), parts.rem_euclid(100));
    let up = rest > 50 || (rest == 50 && whole.rem_euclid(2) == 1);
    if up { whole.saturating_add(1) } else { whole }
}

fn refused(code: &str) -> Vec<Answer> {
    vec![Answer::Refused(code.to_owned())]
}

fn moved(movement: u32, found: &Mov) -> Answer {
    Answer::Moved {
        movement,
        state: found.state,
        reason: found.reason.clone(),
    }
}

impl Model {
    /// The model at the start, with empty wallets.
    #[must_use]
    pub fn new(setup: Setup) -> Self {
        Self {
            now: setup.start_ms,
            balances: vec![0; setup.owners.len()],
            funded: 0,
            fees: 0,
            taxes: 0,
            fee: setup.fee,
            daily: setup.daily,
            clear: true,
            blocked: BTreeMap::new(),
            quotes: BTreeMap::new(),
            movements: BTreeMap::new(),
            setup,
        }
    }

    /// Takes a step if the answer is one the documents allow; else gives what they allow.
    ///
    /// # Errors
    /// The allowed answers, if the given one is not among them. The model is then unchanged.
    pub fn take(&mut self, op: &Op, seen: &Answer) -> Result<(), Vec<Answer>> {
        let mut next = self.clone();
        let allowed = next.step(op, seen);
        if allowed.contains(seen) {
            *self = next;
            Ok(())
        } else {
            Err(allowed)
        }
    }

    /// Carries the step out and gives the answers allowed for it. `seen` only chooses where
    /// the documents name no order between two refusals.
    fn step(&mut self, op: &Op, seen: &Answer) -> Vec<Answer> {
        match *op {
            Op::Quote {
                id,
                from,
                to,
                units,
                second,
            } => self.quote(id, (from, to), units, second),
            Op::Submit {
                quote,
                key,
                confirm,
                wrong,
            } => self.submit(quote, key, confirm, wrong, seen),
            Op::Decide {
                movement,
                approve,
                who,
            } => self.decide(movement, approve, who, seen),
            Op::Expire => self.expire(),
            Op::Fund { wallet, units } => self.fund(wallet, units),
            Op::Clock { secs } => {
                self.now = self.now.saturating_add(secs.saturating_mul(1000));
                vec![Answer::Done]
            }
            Op::Rules { fee, daily } => {
                (self.fee, self.daily) = (fee, daily);
                vec![Answer::Done]
            }
            Op::Block { wallet, side } => {
                match side {
                    Some(side) => self.blocked.insert(wallet, side),
                    None => self.blocked.remove(&wallet),
                };
                vec![Answer::Done]
            }
            Op::Screen { clear } => {
                self.clear = clear;
                vec![Answer::Done]
            }
        }
    }

    fn owner(&self, wallet: usize) -> usize {
        self.setup.owners.get(wallet).copied().unwrap_or(usize::MAX)
    }

    fn balance(&self, wallet: usize) -> i64 {
        self.balances.get(wallet).copied().unwrap_or(0)
    }

    fn add(&mut self, wallet: usize, units: i64) {
        if let Some(balance) = self.balances.get_mut(wallet) {
            *balance = balance.saturating_add(units);
        }
    }

    fn stops_out(&self, wallet: usize) -> bool {
        self.blocked
            .get(&wallet)
            .is_some_and(|side| side.stops_out())
    }

    fn stops_in(&self, wallet: usize) -> bool {
        self.blocked
            .get(&wallet)
            .is_some_and(|side| side.stops_in())
    }

    fn fund(&mut self, wallet: usize, units: i64) -> Vec<Answer> {
        if self.stops_in(wallet) {
            return refused("WLT-1002");
        }
        self.add(wallet, units);
        self.funded = self.funded.saturating_add(units);
        vec![Answer::Done]
    }

    /// State of the endpoints (`MOV-013`): the source, and an own wallet that receives.
    fn standing(&self, from: usize, to: usize) -> Option<&'static str> {
        if self.stops_out(from) {
            Some("WLT-1105")
        } else if self.owner(from) == self.owner(to) && self.stops_in(to) {
            Some("WLT-1106")
        } else {
            None
        }
    }

    fn day(&self, ms: i64) -> i64 {
        ms.saturating_add(self.setup.offset_ms).div_euclid(DAY_MS)
    }

    /// Whether this amount passes the limit of the day of the payer at this moment.
    fn within(&self, party: usize, at: i64, units: i64) -> bool {
        let used: i64 = self
            .movements
            .values()
            .filter(|m| m.state == "completed" && self.day(m.created) == self.day(at))
            .filter_map(|m| self.quotes.get(&m.quote))
            .filter(|q| self.owner(q.from) == party)
            .map(|q| q.units)
            .sum();
        used.saturating_add(units) <= self.daily
    }

    fn duplicate(&self, from: usize, to: usize, units: i64) -> bool {
        let since = self.now.saturating_sub(self.setup.window_ms);
        self.movements.values().any(|m| {
            let same = self.quotes.get(&m.quote);
            m.created >= since && same.is_some_and(|q| (q.from, q.to, q.units) == (from, to, units))
        })
    }

    fn quote(&mut self, id: u32, ends: (usize, usize), units: i64, second: bool) -> Vec<Answer> {
        let (from, to) = ends;
        if from == to {
            return refused("WLT-1104");
        }
        if let Some(code) = self.standing(from, to) {
            return refused(code);
        }
        let fee = if self.owner(from) == self.owner(to) {
            0
        } else {
            self.fee
        };
        let tax = tax_of(fee);
        let total = units.saturating_add(fee).saturating_add(tax);
        if !self.within(self.owner(from), self.now, units) {
            return refused("WLT-1201");
        }
        if self.balance(from) < total {
            return refused("WLT-1003");
        }
        let duplicate = self.duplicate(from, to, units);
        let quote = Quote {
            from,
            to,
            units,
            fee,
            tax,
            expires: self.now.saturating_add(self.setup.quote_ms),
            second,
            used: false,
        };
        self.quotes.insert(id, quote);
        vec![Answer::Quoted {
            fee,
            tax,
            total,
            duplicate,
        }]
    }

    fn submit(
        &mut self,
        quote: u32,
        key: u32,
        confirm: bool,
        wrong: bool,
        seen: &Answer,
    ) -> Vec<Answer> {
        let Some(asked) = self.quotes.get(&quote).cloned() else {
            return refused("WLT-1102");
        };
        // One key of one person has one effect, for ever (MOV-011).
        if let Some(first) = self.movements.get(&key) {
            let same_party = self
                .quotes
                .get(&first.quote)
                .is_some_and(|q| self.owner(q.from) == self.owner(asked.from));
            if same_party {
                return if first.quote == quote {
                    vec![moved(key, first)]
                } else {
                    refused("WLT-0007")
                };
            }
        }
        let gone = asked.used || self.now >= asked.expires;
        if gone || wrong {
            let mut allowed = Vec::new();
            if gone {
                allowed.extend(refused("WLT-1102"));
            }
            if wrong {
                allowed.extend(refused("WLT-1114"));
            }
            return allowed;
        }
        if !confirm && self.duplicate(asked.from, asked.to, asked.units) {
            return refused("WLT-1107");
        }
        if let Some(used) = self.quotes.get_mut(&quote) {
            used.used = true;
        }
        let new = Mov {
            quote,
            state: "received",
            reason: None,
            created: self.now,
        };
        self.movements.insert(key, new);
        match self.standing(asked.from, asked.to) {
            None if asked.second => self.set(key, "awaiting_approval", None),
            _ => self.book(key, seen),
        }
        self.present(key)
    }

    fn present(&self, key: u32) -> Vec<Answer> {
        self.movements
            .get(&key)
            .map(|m| moved(key, m))
            .into_iter()
            .collect()
    }

    fn set(&mut self, key: u32, state: &'static str, reason: Option<String>) {
        if let Some(found) = self.movements.get_mut(&key) {
            (found.state, found.reason) = (state, reason);
        }
    }

    /// All checks of `MOV-013` in their order, then the booking.
    fn book(&mut self, key: u32, seen: &Answer) {
        let Some(found) = self.movements.get(&key).cloned() else {
            return;
        };
        let Some(q) = self.quotes.get(&found.quote).cloned() else {
            return;
        };
        let total = q.units.saturating_add(q.fee).saturating_add(q.tax);
        let early = self.standing(q.from, q.to).or_else(|| {
            if !self.within(self.owner(q.from), found.created, q.units) {
                Some("WLT-1201")
            } else if self.clear {
                None
            } else {
                Some("WLT-1110")
            }
        });
        let mut last = Vec::new();
        if self.balance(q.from) < total {
            last.push("WLT-1003");
        }
        if self.stops_in(q.to) {
            last.push("WLT-1002");
        }
        // The ledger finds both of these when it posts; no document orders them.
        let chosen = early.or_else(|| {
            let said = match seen {
                Answer::Moved { reason, .. } => reason.as_deref(),
                _ => None,
            };
            last.iter()
                .copied()
                .find(|c| Some(*c) == said)
                .or(last.first().copied())
        });
        if let Some(code) = chosen {
            self.set(key, "refused", Some(code.to_owned()));
            return;
        }
        self.add(q.from, total.saturating_neg());
        self.add(q.to, q.units);
        self.fees = self.fees.saturating_add(q.fee);
        self.taxes = self.taxes.saturating_add(q.tax);
        self.set(key, "completed", None);
    }

    fn decide(&mut self, key: u32, approve: bool, who: Who, seen: &Answer) -> Vec<Answer> {
        let Some(found) = self.movements.get(&key).cloned() else {
            return refused("WLT-0004");
        };
        let Some(q) = self.quotes.get(&found.quote).cloned() else {
            return refused("WLT-0004");
        };
        if !q.second {
            return refused("WLT-0004");
        }
        match who {
            Who::Payer => return refused("WLT-1114"),
            Who::Stranger => return refused("WLT-0004"),
            Who::Guardian => {}
        }
        if found.state != "awaiting_approval" {
            // Nothing changes; the documents do not say which of the two answers.
            let mut allowed = self.present(key);
            allowed.extend(refused("WLT-1114"));
            return allowed;
        }
        if self.now >= q.expires {
            self.set(key, "expired", None);
            return refused("WLT-1114");
        }
        if approve {
            self.book(key, seen);
        } else {
            self.set(key, "cancelled", None);
        }
        self.present(key)
    }

    fn expire(&mut self) -> Vec<Answer> {
        let over: Vec<u32> = self
            .movements
            .iter()
            .filter(|(_, m)| m.state == "awaiting_approval")
            .filter(|(_, m)| {
                let quote = self.quotes.get(&m.quote);
                quote.is_some_and(|q| self.now >= q.expires)
            })
            .map(|(key, _)| *key)
            .collect();
        for key in over {
            self.set(key, "expired", None);
        }
        vec![Answer::Done]
    }
}
