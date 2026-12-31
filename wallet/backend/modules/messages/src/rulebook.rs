// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The document `message_rules` as this module reads it (messages.md §15, `MSG-001`). A
//! document with one fault is refused whole, so that no message is lost without a word.

use std::collections::{BTreeMap, BTreeSet};

use kit_contract::{Code, Module, Value};

use crate::ports::{Choice, Kind, Rule, Step};
use crate::{MessageCategory, MessageChannel, MessageTopic};

/// The most rules of a document, and the most placeholders of a rule.
const MOST_RULES: usize = 1000;
const MOST_PLACES: usize = 20;

/// The place of a rule that this module cannot follow, such as `rules.3.topic`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadRule(pub String);

/// The rules in force.
#[derive(Clone, Debug, Default)]
pub struct RuleBook {
    all: Vec<(BTreeSet<String>, Rule)>,
}

/// One object whose every member is read once: what is left over is a fault.
struct Members<'a> {
    left: BTreeMap<&'a str, &'a Value>,
}

impl<'a> Members<'a> {
    fn of(value: &'a Value) -> Option<Self> {
        let left = value.as_object()?.iter();
        let left = left.map(|(name, value)| (name.as_str(), value)).collect();
        Some(Self { left })
    }

    fn word(&mut self, name: &'static str) -> Result<&'a str, &'static str> {
        let found = self.left.remove(name).and_then(Value::as_str);
        found.ok_or(name)
    }

    /// A list that may be left out.
    fn list(&mut self, name: &'static str) -> Result<&'a [Value], &'static str> {
        match self.left.remove(name) {
            None => Ok(&[]),
            Some(value) => value.as_array().map(Vec::as_slice).ok_or(name),
        }
    }

    /// A mark that is off when it is left out.
    fn mark(&mut self, name: &'static str) -> Result<bool, &'static str> {
        match self.left.remove(name) {
            None => Ok(false),
            Some(value) => value.as_bool().ok_or(name),
        }
    }
}

fn topic(word: &str) -> Option<MessageTopic> {
    use MessageTopic::{Money, Offers, Security, Service};
    let all = [Security, Money, Service, Offers];
    all.into_iter().find(|topic| topic.code() == word)
}

fn category(word: &str) -> Option<MessageCategory> {
    use MessageCategory::{Account, Card, Loan, Offer, Payment, Savings, Support, System};
    let all = [
        Account, Payment, Card, Loan, Savings, Support, System, Offer,
    ];
    all.into_iter().find(|category| category.code() == word)
}

fn kind(word: &str) -> Option<Kind> {
    Some(match word {
        "money" => Kind::Money,
        "date" => Kind::Date,
        "masked_account" => Kind::MaskedAccount,
        "party_name" => Kind::PartyName,
        "text" => Kind::Text,
        _ => return None,
    })
}

/// The channels in their order; `sms_after_push` waits whether the push is shown. The inbox
/// always gets the message and is not named.
fn steps(all: &[Value]) -> Option<Vec<Step>> {
    let mut steps: Vec<Step> = Vec::new();
    for word in all {
        let (channel, after_push) = match word.as_str()? {
            "push" => (MessageChannel::Push, false),
            "sms" => (MessageChannel::Sms, false),
            "sms_after_push" => (MessageChannel::Sms, true),
            "email" => (MessageChannel::Email, false),
            _ => return None,
        };
        let there = |of| steps.iter().any(|step| step.channel == of);
        if there(channel) || (after_push && !there(MessageChannel::Push)) {
            return None;
        }
        steps.push(Step {
            channel,
            after_push,
        });
    }
    Some(steps)
}

fn places(all: &[Value]) -> Option<Vec<(String, Kind)>> {
    let mut found = BTreeMap::new();
    for value in all {
        let mut members = Members::of(value)?;
        let name = Code::parse(members.word("name").ok()?).ok()?;
        let kind = kind(members.word("type").ok()?)?;
        let twice = found.insert(name.as_str().to_owned(), kind).is_some();
        if twice || !members.left.is_empty() {
            return None;
        }
    }
    (found.len() <= MOST_PLACES).then(|| found.into_iter().collect())
}

/// `module.event`.
fn event(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    let (module, event) = name.split_once('.')?;
    let letters = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphabetic());
    (letters(module) && letters(event)).then(|| name.to_owned())
}

fn sender(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    let known = Module::ALL.iter().any(|module| module.name() == name);
    known.then(|| name.to_owned())
}

fn rule(value: &Value) -> Result<(BTreeSet<String>, Rule), &'static str> {
    let mut members = Members::of(value).ok_or("rule")?;
    let template_key = Code::parse(members.word("templateKey")?).map_err(|_| "templateKey")?;
    let events = members.list("events")?.iter().map(event);
    let events: BTreeSet<_> = events.collect::<Option<_>>().ok_or("events")?;
    let senders = members.list("senders")?.iter().map(sender);
    let senders: Vec<_> = senders.collect::<Option<_>>().ok_or("senders")?;
    let to = members.word("to")?;
    let topic = topic(members.word("topic")?).ok_or("topic")?;
    let choice = match members.word("off")? {
        "no" => Choice::Fixed,
        "yes" => Choice::Any,
        "one" => Choice::One,
        _ => return Err("off"),
    };
    let rule = Rule {
        template_key,
        to: Code::parse(to).map_err(|_| "to")?.as_str().to_owned(),
        senders,
        topic,
        category: category(members.word("category")?).ok_or("category")?,
        steps: steps(members.list("channels")?).ok_or("channels")?,
        critical: members.mark("critical")?,
        closure: members.mark("closure")?,
        placeholders: places(members.list("placeholders")?).ok_or("placeholders")?,
        choice,
        cash: members.mark("cash")?,
        also_previous: members.mark("alsoPrevious")?,
    };
    if !members.left.is_empty() {
        return Err("rule");
    }
    // Nobody switches off what protects them, and an offer is never forced on anybody.
    let fitting = match topic {
        MessageTopic::Security => choice == Choice::Fixed,
        MessageTopic::Offers => choice == Choice::Any,
        MessageTopic::Money | MessageTopic::Service => true,
    };
    if !fitting {
        return Err("off");
    }
    let has = |of| rule.steps.iter().any(|step| step.channel == of);
    if rule.cash && !has(MessageChannel::Sms) {
        return Err("cash");
    }
    if events.is_empty() && rule.senders.is_empty() {
        return Err("events");
    }
    Ok((events, rule))
}

impl RuleBook {
    /// Reads the document `message_rules`.
    ///
    /// # Errors
    /// The first place that this module cannot follow; then no rule of the document counts.
    pub fn read(document: &Value) -> Result<Self, BadRule> {
        let bad = |place: &str| BadRule(place.to_owned());
        let mut members = Members::of(document).ok_or_else(|| bad("rules"))?;
        let rules = members.list("rules").map_err(bad)?;
        if !members.left.is_empty() || rules.len() > MOST_RULES {
            return Err(bad("rules"));
        }
        let mut all: Vec<(BTreeSet<String>, Rule)> = Vec::new();
        for (at, value) in rules.iter().enumerate() {
            let place = |name: &str| BadRule(format!("rules.{at}.{name}"));
            let (events, one) = rule(value).map_err(place)?;
            for (others, other) in &all {
                // One key asks for the same places everywhere: it has one text.
                let same = other.template_key == one.template_key;
                if same && other.placeholders != one.placeholders {
                    return Err(place("placeholders"));
                }
                // A module that sends a key names no event: one rule must answer.
                if same && !other.senders.is_empty() && !one.senders.is_empty() {
                    return Err(place("senders"));
                }
                // The same person would get the same message twice.
                if same && other.to == one.to && !others.is_disjoint(&events) {
                    return Err(place("events"));
                }
            }
            all.push((events, one));
        }
        Ok(Self { all })
    }

    /// The rules of an event.
    #[must_use]
    pub fn of_event(&self, event: &str) -> Vec<Rule> {
        let all = self.all.iter();
        let of = all.filter(|(events, _)| events.contains(event));
        of.map(|(_, rule)| rule.clone()).collect()
    }

    /// The rule of a key: the one with senders where there are several.
    #[must_use]
    pub fn of_key(&self, template_key: &str) -> Option<Rule> {
        let of = |rule: &&Rule| rule.template_key.as_str() == template_key;
        let all = || self.all.iter().map(|(_, rule)| rule).filter(of);
        let sent = all().find(|rule| !rule.senders.is_empty());
        sent.or_else(|| all().next()).cloned()
    }

    /// Every rule.
    #[must_use]
    pub fn all(&self) -> Vec<Rule> {
        self.all.iter().map(|(_, rule)| rule.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    fn one() -> Value {
        json!({"templateKey": "cash_in_done", "events": ["movement.completed"], "to": "receiver",
            "senders": ["agents"], "topic": "money", "category": "payment", "off": "no",
            "channels": ["push", "sms_after_push"], "cash": true,
            "placeholders": [{"name": "money", "type": "money"}]})
    }

    fn with(name: &str, value: Value) -> Value {
        let mut rule = one();
        rule.as_object_mut().unwrap().insert(name.to_owned(), value);
        rule
    }

    fn read(rules: &[Value]) -> Result<RuleBook, BadRule> {
        RuleBook::read(&json!({"rules": rules}))
    }

    // Verifies: MSG-001.
    #[test]
    fn a_rule_is_found_by_its_event_and_by_its_key() {
        let book = read(&[one()]).unwrap();
        assert_eq!(book.of_event("movement.completed").len(), 1);
        assert!(book.of_event("movement.failed").is_empty());
        let rule = book.of_key("cash_in_done").unwrap();
        assert_eq!(rule.senders, ["agents"]);
        assert!(rule.steps.last().unwrap().after_push && rule.cash && !rule.critical);
        assert_eq!(rule.choice, Choice::Fixed);
        assert!(book.of_key("cash_in").is_none());
        assert_eq!(book.all().len(), 1);
    }

    // Verifies: MSG-001, MSG-005.
    #[test]
    fn a_document_with_one_fault_is_refused_whole() {
        for (name, value) in [
            ("templateKey", json!("Cash In")),
            ("events", json!(["movement"])),
            ("senders", json!(["nobody"])),
            ("to", json!("")),
            ("topic", json!("news")),
            ("category", json!("cash")),
            ("off", json!("maybe")),
            ("channels", json!(["sms_after_push"])),
            ("channels", json!(["push", "push"])),
            ("channels", json!(["voice"])),
            ("critical", json!("yes")),
            ("placeholders", json!([{"name": "money"}])),
            ("placeholders", json!([{"name": "a", "type": "secret"}])),
        ] {
            let refused = read(&[one(), with(name, value)]).unwrap_err();
            assert_eq!(refused, BadRule(format!("rules.1.{name}")));
        }
        let unknown = read(&[with("extra", json!(1))]).unwrap_err();
        assert_eq!(unknown, BadRule("rules.0.rule".to_owned()));
        assert!(RuleBook::read(&json!([])).is_err());
        assert!(RuleBook::read(&json!({"rules": [], "other": 1})).is_err());
        // Without cash there is no sender name for cash.
        let mail = with("channels", json!(["email"]));
        assert_eq!(read(&[mail]).unwrap_err().0, "rules.0.cash");
    }

    // Verifies: MSG-040.
    #[test]
    fn nobody_can_switch_off_what_protects_them() {
        let mut rule = with("topic", json!("security"));
        assert!(read(&[rule.clone()]).is_ok());
        for off in ["yes", "one"] {
            rule.as_object_mut()
                .unwrap()
                .insert("off".to_owned(), json!(off));
            assert_eq!(read(&[rule.clone()]).unwrap_err().0, "rules.0.off");
        }
        assert_eq!(
            read(&[with("topic", json!("offers"))]).unwrap_err().0,
            "rules.0.off"
        );
    }

    // Verifies: MSG-002.
    #[test]
    fn no_person_gets_one_message_twice_and_one_rule_answers_a_sender() {
        assert_eq!(read(&[one(), one()]).unwrap_err().0, "rules.1.senders");
        let quiet = with("senders", json!([]));
        assert_eq!(read(&[one(), quiet]).unwrap_err().0, "rules.1.events");
        let mut other = with("senders", json!([]));
        let members = other.as_object_mut().unwrap();
        members.insert("to".to_owned(), json!("payer"));
        let book = read(&[other.clone(), one()]).unwrap();
        assert_eq!(book.of_event("movement.completed").len(), 2);
        assert_eq!(book.of_key("cash_in_done").unwrap().to, "receiver");
        let members = other.as_object_mut().unwrap();
        members.insert("placeholders".to_owned(), json!([]));
        assert_eq!(read(&[one(), other]).unwrap_err().0, "rules.1.placeholders");
        let nobody = json!({"templateKey": "a", "to": "owner", "topic": "money", "off": "no",
            "category": "payment"});
        assert_eq!(read(&[nobody]).unwrap_err().0, "rules.0.events");
    }
}
