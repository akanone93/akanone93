// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the engine knows of the owner of a wallet, asked from `people` with `party.GetMasked`
//! in the engine's own words (`ARC-001`). No answer is `level0`, with which nothing is allowed.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use kit_contract::{
    Assurance, Declared, Effect, Misfit, Module, Operation, Reading, Rule, Value, Wire,
};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Clock, PartyId};
use kit_program::ask::{Asking, Question};
use std::sync::Arc;

/// The longest time of one question.
const TIME: Duration = Duration::from_secs(2);
/// How long an answer counts after it came: the longest that any answer about a person is
/// kept (`PTY-061`).
const KEPT_MS: i64 = 5_000;
/// The longest life of a quote (`movement.quoteLifetime`): a level that rose within it counts
/// as the lowest of that time, so that no rise lifts the limits of a quote.
const RISE_MS: i64 = 900_000;

/// `party.GetMasked`.
struct GetMasked;

struct Asked(String);

/// The fields that the engine reads of the answer.
struct Masked {
    party: String,
    active: bool,
    level: u8,
    name: Option<String>,
}

fn unread() -> Misfit {
    Misfit {
        field: "party",
        rule: Rule::Form,
    }
}

impl Wire for Asked {
    fn decode(_: Value, _: Reading) -> Result<Self, Misfit> {
        Err(unread())
    }

    fn write(&self) -> Value {
        serde_json::json!({ "partyId": self.0 })
    }
}

impl Wire for Masked {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        let party = value.get("party").ok_or_else(unread)?;
        let text = |name| party.get(name).and_then(Value::as_str);
        let level = match text("level") {
            Some("PARTY_LEVEL_LEVEL1") => 1,
            Some("PARTY_LEVEL_LEVEL2") => 2,
            Some("PARTY_LEVEL_LEVEL3") => 3,
            Some("PARTY_LEVEL_LEVEL0") => 0,
            _ => return Err(unread()),
        };
        Ok(Self {
            party: text("partyId").ok_or_else(unread)?.to_owned(),
            active: text("state") == Some("PARTY_STATE_ACTIVE"),
            level,
            name: text("displayName").map(str::to_owned),
        })
    }

    fn write(&self) -> Value {
        serde_json::json!({ "party": { "partyId": self.party } })
    }
}

impl Declared for GetMasked {
    const OPERATION: &'static Operation = &Operation {
        name: "GetMasked",
        full_name: "party.GetMasked",
        effect: Effect::Reads,
        access: &[],
        permissions: &[],
        feature: "",
        assurance: Assurance::Al0,
        steps: &[],
        acts: &[],
        confirmation: "",
        part: "",
        takes_id: false,
    };
    type Request = Asked;
    type Answer = Masked;
}

/// An answer counts only about the person who was asked for, who is active and above
/// `level0`.
fn usable(answer: Masked, asked: &str) -> Option<Known> {
    let good = answer.party == asked && answer.active && answer.level > 0;
    good.then_some(Known {
        level: answer.level,
        name: answer.name,
    })
}

/// An active customer above `level0`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Known {
    pub(crate) level: u8,
    /// The masked display name.
    pub(crate) name: Option<String>,
}

#[derive(Default)]
struct Person {
    /// The latest answer and when it came; nothing after a question without a good answer.
    latest: Option<(i64, Known)>,
    /// The levels of the last [`RISE_MS`], each with its time.
    seen: Vec<(i64, u8)>,
}

#[derive(Default)]
struct Memory {
    persons: BTreeMap<PartyId, Person>,
    swept: i64,
}

/// The part `people`; without its address every customer is `level0`.
pub struct People {
    asking: Option<Asking>,
    clock: Arc<dyn Clock>,
    memory: Mutex<Memory>,
    pub(crate) boundaries: Boundaries,
}

impl People {
    /// Over these connections.
    #[must_use]
    pub fn new(asking: Option<Asking>, clock: Arc<dyn Clock>) -> Self {
        Self {
            asking,
            clock,
            memory: Mutex::default(),
            boundaries: Boundaries::default(),
        }
    }

    /// Asks about this party, before a transaction.
    pub(crate) async fn learn(&self, party: PartyId, purpose: &str) {
        self.boundaries
            .step_boundary(Boundary::new("engine.Learn", "ask", Moment::BeforeSending));
        let answer = self.ask(party, purpose).await;
        self.keep(party, answer);
    }

    async fn ask(&self, party: PartyId, purpose: &str) -> Option<Known> {
        let question = Question {
            purpose,
            key: None,
            pass: None,
            time: TIME,
        };
        let request = Asked(party.to_string());
        let answer = self
            .asking
            .as_ref()?
            .ask::<GetMasked>(Module::Parties, &request, question)
            .await
            .ok()?;
        usable(answer, &request.0)
    }

    fn keep(&self, party: PartyId, answer: Option<Known>) {
        let now = self.clock.now().unix_millis();
        let since = now.saturating_sub(RISE_MS);
        let mut memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        if memory.swept < since {
            memory.swept = now;
            memory
                .persons
                .retain(|_, p| p.seen.iter().any(|(at, _)| *at >= since));
        }
        let person = memory.persons.entry(party).or_default();
        person.seen.retain(|(at, _)| *at >= since);
        if let Some(known) = &answer {
            // One entry for each level is enough: the newest.
            person.seen.retain(|(_, level)| *level != known.level);
            person.seen.push((now, known.level));
        }
        person.latest = answer.map(|known| (now, known));
    }

    /// What was just learned; nothing means `level0`.
    pub(crate) fn known(&self, party: PartyId) -> Option<Known> {
        let now = self.clock.now().unix_millis();
        let memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        let person = memory.persons.get(&party)?;
        let (at, known) = person.latest.as_ref()?;
        if now.saturating_sub(*at) > KEPT_MS {
            return None;
        }
        let since = now.saturating_sub(RISE_MS);
        let recent = person.seen.iter().filter(|(at, _)| *at >= since);
        let level = recent.map(|(_, level)| *level).min()?.min(known.level);
        Some(Known {
            level,
            name: known.name.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

    use std::sync::atomic::{AtomicI64, Ordering};

    use kit_ids::{Instant, SystemClock, SystemRandom};

    use super::*;

    struct At(AtomicI64);

    impl Clock for At {
        fn now(&self) -> Instant {
            Instant::from_unix_millis(self.0.load(Ordering::SeqCst)).unwrap()
        }
    }

    fn level(level: u8) -> Known {
        Known { level, name: None }
    }

    // Verifies: PTY-061, MOV-013.
    #[test]
    fn a_rise_lifts_nothing_and_an_old_answer_counts_for_nothing() {
        let clock = Arc::new(At(AtomicI64::new(1_000_000_000)));
        let people = People::new(None, clock.clone());
        let party = PartyId::new(&SystemClock, &SystemRandom);
        let pass = |ms| clock.0.fetch_add(ms, Ordering::SeqCst);
        assert_eq!(people.known(party), None);
        people.keep(party, Some(level(1)));
        pass(60_000);
        people.keep(party, Some(level(2)));
        assert_eq!(people.known(party), Some(level(1)));
        pass(KEPT_MS + 1);
        assert_eq!(people.known(party), None);
        pass(RISE_MS);
        people.keep(party, Some(level(2)));
        assert_eq!(people.known(party), Some(level(2)));
        // A lowered level counts at once; no answer takes everything away.
        people.keep(party, Some(level(1)));
        assert_eq!(people.known(party), Some(level(1)));
        people.keep(party, None);
        assert_eq!(people.known(party), None);
    }

    // Verifies: MOV-013.
    #[test]
    fn only_an_answer_about_the_person_who_is_active_and_above_level0_counts() {
        let answer = |party: &str, active, level| Masked {
            party: party.to_owned(),
            active,
            level,
            name: None,
        };
        assert_eq!(usable(answer("a", true, 1), "a"), Some(level(1)));
        assert_eq!(usable(answer("b", true, 1), "a"), None);
        assert_eq!(usable(answer("a", false, 1), "a"), None);
        assert_eq!(usable(answer("a", true, 0), "a"), None);
    }
}
