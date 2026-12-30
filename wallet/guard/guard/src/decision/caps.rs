// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Step 8 of the decision: is everything within the caps, and if not, from when on is it
//! (`modules/guard.md` §4.5)?

use proofs::{Currency, Instant, Money, ProofClass, Word as _};

use super::Backed;
use super::order::Order;
use crate::policy::{Cap, CapKind, CapOf, CapValue, PolicyContent};
use crate::time::{DAY, HOUR, MINUTE, after, before, start_of};

/// A piece of time for which permits are counted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Window {
    /// One minute.
    Minute,
    /// One hour.
    Hour,
    /// A business day.
    Day,
    /// The last 24 h, counted in whole hours: up to one hour more, never less.
    Rolling,
}

/// What was counted for a subject in one piece of time. Rolling windows are sums of hours.
#[derive(Clone)]
pub struct Bucket {
    /// What is counted, such as `party:<id>`.
    pub scope: String,
    /// The kind of the piece of time.
    pub window: Window,
    /// Its beginning.
    pub start: Instant,
    /// Currency of the amount.
    pub currency: Currency,
    /// Sum of the amounts.
    pub amount: u64,
    /// Number of permits.
    pub count: u64,
}

/// What a counter must not exceed once the permit is added, for the database to hold as well.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Limit {
    /// What is counted.
    pub scope: String,
    /// The kind of the piece of time in which it is stored.
    pub window: Window,
    /// The beginning of the present piece.
    pub start: Instant,
    /// The highest sum, where the cap is one of amounts.
    pub most_amount: Option<u64>,
    /// The highest number, where the cap is one of numbers.
    pub most_count: Option<u64>,
    /// How far back the pieces count with this one, in milliseconds.
    pub span: u64,
}

/// The counters and limits of a permit.
pub(crate) type Counted = (Vec<(String, Window)>, Vec<Limit>);

/// The counters that a decision about this order can look at.
pub(crate) fn scopes(order: &Order, backed: &Backed, policy: &PolicyContent) -> Vec<String> {
    let currency = backed.leaves.currency();
    let caps = Caps {
        policy,
        currency,
        reduced: false,
    };
    let mood = |safe| Mood {
        now: order.not_after,
        day_begins: 0,
        reduced: false,
        safe,
        counted: false,
    };
    let mut lines = caps.of_the_cell(order, backed);
    lines.extend(caps.of_the_destination(order, backed));
    for safe in [false, true] {
        lines.extend(caps.of_the_person(order, backed, mood(safe)));
    }
    let mut scopes: Vec<String> = lines.into_iter().map(|line| line.scope).collect();
    // The permit is decided before `not_after`: a quiet period that ends in between still acts.
    if let (Some(_), Some(party)) = (backed.quiet_until, order.party()) {
        scopes.push(format!("quiet:{}", proofs::Word::write(party)));
    }
    scopes.sort();
    scopes.dedup();
    scopes
}

/// One limit for each counter: of several caps on it the tightest.
fn limits(lines: &[Line], mood: Mood) -> Vec<Limit> {
    let tighter = |one: Option<u64>, two: Option<u64>| match (one, two) {
        (Some(one), Some(two)) => Some(one.min(two)),
        (one, two) => one.or(two),
    };
    let mut limits: Vec<Limit> = Vec::new();
    for line in lines {
        let Some(window) = line.window else {
            continue;
        };
        let span = if window == Window::Rolling { DAY } else { 0 };
        let stored = window.stored();
        let new = Limit {
            scope: line.scope.clone(),
            window: stored,
            start: stored.begins(mood),
            most_amount: line.limit.filter(|_| !line.in_number),
            most_count: line.limit.filter(|_| line.in_number),
            span,
        };
        let same = limits
            .iter_mut()
            .find(|old| old.scope == new.scope && old.window == new.window);
        if let Some(old) = same {
            old.most_amount = tighter(old.most_amount, new.most_amount);
            old.most_count = tighter(old.most_count, new.most_count);
            old.span = old.span.max(new.span);
        } else {
            limits.push(new);
        }
    }
    limits
}

/// A cap that the new permit would exceed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reached {
    /// The cap.
    pub kind: CapKind,
    /// From when on it is possible again; nothing if it never is.
    pub again: Option<Instant>,
}

/// The state in which the caps are read.
#[derive(Clone, Copy)]
pub(crate) struct Mood {
    pub(crate) now: Instant,
    pub(crate) day_begins: u64,
    /// The reduced values apply.
    pub(crate) reduced: bool,
    /// Only the quiet cap is left to a person.
    pub(crate) safe: bool,
    /// The amount was counted for the person with an earlier instruction of the same movement.
    pub(crate) counted: bool,
}

struct Line {
    kind: CapKind,
    scope: String,
    window: Option<Window>,
    /// Nothing if the policy has no cap for this currency. Then nothing is allowed.
    limit: Option<u64>,
    in_number: bool,
}

fn destination(order: &Order, backed: &Backed) -> String {
    match &backed.registered {
        Some(registered) => format!("registered:{}", registered.id),
        None => format!(
            "destination:{}/{}",
            order.exit.write(),
            order.to_stored.write()
        ),
    }
}

/// Refuses if one cap would be exceeded. Of several it names one that is not of a single person
/// first, and the time at which the last of them is free.
pub(crate) fn check(
    order: &Order,
    backed: &Backed,
    policy: &PolicyContent,
    buckets: &[Bucket],
    mood: Mood,
) -> Result<Counted, Reached> {
    let currency = backed.leaves.currency();
    let caps = Caps {
        policy,
        currency,
        reduced: mood.reduced,
    };
    let mut lines = caps.of_the_cell(order, backed);
    lines.extend(caps.of_the_destination(order, backed));
    if !mood.counted {
        lines.extend(caps.of_the_person(order, backed, mood));
    }
    let reached: Vec<Reached> = lines
        .iter()
        .filter_map(|line| line.check(&backed.leaves, buckets, mood, backed.quiet_until))
        .collect();
    let Some(first) = reached.first() else {
        let mut counted: Vec<(String, Window)> = Vec::new();
        for line in &lines {
            let under = line
                .window
                .map(|window| (line.scope.clone(), window.stored()));
            if let Some(under) = under.filter(|under| !counted.contains(under)) {
                counted.push(under);
            }
        }
        return Ok((counted, limits(&lines, mood)));
    };
    let named = reached.iter().find(|one| !one.kind.is_personal());
    let again = reached
        .iter()
        .map(|one| one.again)
        .collect::<Option<Vec<Instant>>>();
    Err(Reached {
        kind: named.unwrap_or(first).kind,
        again: again.and_then(|all| all.into_iter().max()),
    })
}

struct Caps<'a> {
    policy: &'a PolicyContent,
    currency: &'a Currency,
    reduced: bool,
}

impl Caps<'_> {
    fn number(&self, cap: &Cap) -> u64 {
        if self.reduced {
            cap.reduced.number()
        } else {
            cap.value.number()
        }
    }

    /// The cap for amounts in this currency.
    fn amount(&self, kind: CapKind, of: CapOf) -> Option<&Cap> {
        self.policy.caps(kind, of).find(|cap| {
            matches!(&cap.value, CapValue::Amount(money) if money.currency() == self.currency)
        })
    }

    fn line(&self, kind: CapKind, of: CapOf, scope: String, window: Option<Window>) -> Line {
        Line {
            kind,
            scope,
            window,
            limit: self.amount(kind, of).map(|cap| self.number(cap)),
            in_number: false,
        }
    }

    fn of_the_cell(&self, order: &Order, backed: &Backed) -> Vec<Line> {
        let mut lines = Vec::new();
        for class in backed.classes {
            let none = String::new();
            lines.push(self.line(CapKind::Single, CapOf::Class(*class), none, None));
        }
        let exit = CapOf::Exit(order.exit);
        for (kind, window) in [
            (CapKind::ExitMinute, Window::Minute),
            (CapKind::ExitHour, Window::Hour),
            (CapKind::ExitDay, Window::Day),
        ] {
            let scope = format!("exit:{}", order.exit.write());
            lines.push(self.line(kind, exit, scope.clone(), Some(window)));
            let number = self
                .policy
                .caps(kind, exit)
                .find(|cap| matches!(cap.value, CapValue::Count(_)));
            lines.extend(number.map(|cap| Line {
                kind,
                scope,
                window: Some(window),
                limit: Some(self.number(cap)),
                in_number: true,
            }));
        }
        if backed.classes.contains(&ProofClass::Rule) {
            let (of, scope) = (
                CapOf::Type(order.act),
                format!("rule:{}", order.act.write()),
            );
            lines.push(self.line(CapKind::RuleDay, of, scope, Some(Window::Day)));
        }
        if backed.classes.contains(&ProofClass::Staff) {
            let scope = "staff".to_owned();
            lines.push(self.line(CapKind::StaffDay, CapOf::All, scope, Some(Window::Day)));
        }
        lines.push(Line {
            kind: CapKind::ExitMinute,
            scope: "sign".into(),
            window: Some(Window::Minute),
            limit: Some(u64::from(self.policy.sign_rate)),
            in_number: true,
        });
        lines
    }

    /// A registered destination has a cap of its own. The policy says how much one may have at
    /// most, and which part of it counts while the caps are reduced.
    fn of_the_destination(&self, order: &Order, backed: &Backed) -> Vec<Line> {
        let scope = destination(order, backed);
        let window = Some(Window::Rolling);
        let Some(registered) = &backed.registered else {
            return vec![self.line(CapKind::DestinationDay, CapOf::All, scope, window)];
        };
        let own = &registered.cap_day;
        let limit = self
            .amount(CapKind::RegisteredDay, CapOf::All)
            .filter(|_| own.currency() == self.currency)
            .and_then(|cap| {
                let (own, most) = (
                    own.minor_units().min(cap.value.number()),
                    cap.value.number(),
                );
                if !self.reduced {
                    return Some(own);
                }
                let part = u128::from(own).checked_mul(u128::from(cap.reduced.number()))?;
                u64::try_from(part.checked_div(u128::from(most))?).ok()
            });
        vec![Line {
            kind: CapKind::RegisteredDay,
            scope,
            window,
            limit,
            in_number: false,
        }]
    }

    fn of_the_person(&self, order: &Order, backed: &Backed, mood: Mood) -> Vec<Line> {
        let ruled = [ProofClass::Rule, ProofClass::Staff, ProofClass::Inbound];
        let Some(party) = order.party().map(proofs::Word::write) else {
            return Vec::new();
        };
        if backed.classes.iter().all(|class| ruled.contains(class)) {
            return Vec::new();
        }
        let line = |kind, name: &str| {
            let scope = format!("{name}:{party}");
            self.line(kind, CapOf::All, scope, Some(Window::Rolling))
        };
        let mut lines = vec![line(CapKind::PartyDay, "party")];
        if mood.safe {
            lines.push(line(CapKind::QuietDay, "party"));
        }
        if backed.quiet_until.is_some_and(|until| mood.now < until) {
            lines.push(line(CapKind::QuietDay, "quiet"));
        }
        if backed.ussd {
            lines.push(line(CapKind::UssdDay, "ussd"));
        }
        if backed.classes.contains(&ProofClass::Debit) {
            let none = String::new();
            lines.push(self.line(CapKind::DebitSingle, CapOf::All, none, None));
            lines.push(line(CapKind::DebitDay, "debit"));
        }
        if let Some((software, daily)) = &backed.software {
            let same = daily.currency() == self.currency;
            lines.push(Line {
                kind: CapKind::PartyDay,
                scope: format!("software:{software}"),
                window: Some(Window::Rolling),
                limit: same.then(|| daily.minor_units()),
                in_number: false,
            });
        }
        lines
    }
}

impl Line {
    fn check(
        &self,
        leaves: &Money,
        buckets: &[Bucket],
        mood: Mood,
        quiet_until: Option<Instant>,
    ) -> Option<Reached> {
        let kind = self.kind;
        let never = Some(Reached { kind, again: None });
        let Some(limit) = self.limit else {
            return never;
        };
        let add = if self.in_number {
            1
        } else {
            leaves.minor_units()
        };
        let of_quiet = kind == CapKind::QuietDay && !mood.safe;
        if add > limit {
            let again = quiet_until.filter(|_| of_quiet);
            return Some(Reached { kind, again });
        }
        let window = self.window?;
        let counted: Vec<(Instant, u64)> = buckets
            .iter()
            .filter(|one| one.scope == self.scope && one.window == window.stored())
            .filter(|one| self.in_number || one.currency == *leaves.currency())
            .filter(|one| one.start >= window.begins(mood))
            .map(|one| {
                (
                    one.start,
                    if self.in_number {
                        one.count
                    } else {
                        one.amount
                    },
                )
            })
            .collect();
        let again = window.free(&counted, limit.checked_sub(add)?, mood).err()?;
        let again = match quiet_until.filter(|_| of_quiet) {
            Some(until) => Some(again.map_or(until, |again| again.min(until))),
            None => again,
        };
        Some(Reached { kind, again })
    }
}

impl Window {
    /// The pieces of time in which it is stored.
    const fn stored(self) -> Self {
        match self {
            Self::Rolling => Self::Hour,
            other => other,
        }
    }

    fn begins(self, mood: Mood) -> Instant {
        match self {
            Self::Minute => start_of(mood.now, MINUTE, 0),
            Self::Hour => start_of(mood.now, HOUR, 0),
            Self::Day => start_of(mood.now, DAY, mood.day_begins),
            Self::Rolling => before(start_of(mood.now, HOUR, 0), DAY),
        }
    }

    /// Fine if no more than `room` is counted now. Else when so much has left the window, which
    /// may be at no time that can be said: the answer is then still that there is no room.
    fn free(
        self,
        counted: &[(Instant, u64)],
        room: u64,
        mood: Mood,
    ) -> Result<(), Option<Instant>> {
        let sum = |from: Instant| {
            let parts = counted.iter().filter(|(start, _)| *start >= from);
            parts.map(|(_, used)| *used).fold(0, u64::saturating_add)
        };
        if sum(self.begins(mood)) <= room {
            return Ok(());
        }
        let begins = self.begins(mood);
        Err(match self {
            Self::Minute => Some(after(begins, MINUTE)),
            Self::Hour => Some(after(begins, HOUR)),
            Self::Day => Some(after(begins, DAY)),
            Self::Rolling => {
                let hours = 1..=25_u64;
                let from = hours.map(|hours| after(begins, hours.saturating_mul(HOUR)));
                let mut free = from.filter(|from| sum(*from) <= room);
                free.next().map(|from| after(from, DAY))
            }
        })
    }
}
