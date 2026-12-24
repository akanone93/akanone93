// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rules as data (`risk.md` §4.4): read strictly, checked, and evaluated without any code of the
//! institution. The work of one evaluation is bounded by the limits below.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::condition::{Cond, Facts, depth_ok};
use crate::{RiskDecisionKind, RiskOutcome, RiskRuleMode};

/// The largest text of a rule set.
pub(crate) const MAX_BYTES: usize = 262_144;
/// The most rules of one set.
pub(crate) const MAX_RULES: usize = 500;
/// The most conditions of one rule.
pub(crate) const MAX_NODES: usize = 64;

/// Why a set was refused (`WLT-1701`): the rule and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// The ID of the rule, or `set`.
    pub rule: String,
    /// What is wrong, without any value.
    pub problem: &'static str,
}

/// What a set may name.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// The thresholds of the packs, already in minor units, counts or seconds.
    pub thresholds: BTreeMap<String, Value>,
    /// The keys of the country pack that a share can be taken of.
    pub country_keys: BTreeMap<String, i64>,
    /// The codes of the warnings that exist.
    pub warnings: Vec<String>,
}

/// What a rule asks for when it matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// `challenge`, `hold` or `refuse`.
    pub decision: RiskOutcome,
    /// `approve` or `approve_plus`.
    pub approval: Option<String>,
    /// The warning that must be answered.
    pub warning: Option<String>,
}

/// One rule that runs before the act.
#[derive(Debug, Clone)]
pub(crate) struct Rule {
    pub(crate) id: String,
    pub(crate) pack: String,
    pub(crate) kinds: Vec<String>,
    pub(crate) types: Vec<String>,
    pub(crate) when: Cond,
    pub(crate) unknown_matches: bool,
    pub(crate) outcome: Outcome,
    pub(crate) reason: String,
    pub(crate) priority: u32,
    pub(crate) mode: RiskRuleMode,
    pub(crate) from: i64,
    pub(crate) until: Option<i64>,
    pub(crate) mandatory: bool,
}

/// A checked set of rules.
#[derive(Debug, Clone, Default)]
pub struct RuleSet {
    pub(crate) version: u32,
    pub(crate) rules: Vec<Rule>,
}

impl RuleSet {
    /// Reads the set of the institution beside the mandatory rules of the country pack. A rule
    /// of the institution can neither be mandatory nor replace a mandatory one (`RSK-020`).
    ///
    /// # Errors
    /// The first rule that fails a check, and why.
    pub fn read(
        version: u32,
        institution: &str,
        mandatory: &str,
        catalog: &Catalog,
    ) -> Result<Self, Fault> {
        let mut rules = list(mandatory, catalog, true)?;
        for rule in list(institution, catalog, false)? {
            if rules.iter().any(|other| other.id == rule.id) {
                return Err(fault(&rule.id, "the ID is in use"));
            }
            rules.push(rule);
        }
        if rules.len() > MAX_RULES {
            return Err(fault("set", "too many rules"));
        }
        Ok(Self { version, rules })
    }

    /// The names of the fields that the rules read.
    pub(crate) fn fields(&self) -> Vec<&str> {
        let mut found = Vec::new();
        for rule in &self.rules {
            rule.when.fields(&mut found);
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

pub(crate) fn fault(rule: &str, problem: &'static str) -> Fault {
    let rule = rule.chars().take(60).collect();
    Fault { rule, problem }
}

fn list(text: &str, catalog: &Catalog, mandatory: bool) -> Result<Vec<Rule>, Fault> {
    if text.len() > MAX_BYTES {
        return Err(fault("set", "too large"));
    }
    let values: Vec<Value> =
        serde_json::from_str(text).map_err(|_| fault("set", "not a list of rules"))?;
    if values.len() > MAX_RULES {
        return Err(fault("set", "too many rules"));
    }
    let mut rules: Vec<Rule> = Vec::new();
    for value in &values {
        let id = value.get("id").and_then(Value::as_str).unwrap_or("set");
        let rule = rule(value, catalog, mandatory).map_err(|problem| fault(id, problem))?;
        if rules.iter().any(|other| other.id == rule.id) {
            return Err(fault(id, "the ID is in use"));
        }
        rules.push(rule);
    }
    Ok(rules)
}

const PARTS: &[&str] = &[
    "id",
    "pack",
    "runs",
    "kinds",
    "types",
    "when",
    "when_unknown",
    "outcome",
    "reason_code",
    "priority",
    "mode",
    "valid_from",
    "valid_until",
];

fn rule(value: &Value, catalog: &Catalog, mandatory: bool) -> Result<Rule, &'static str> {
    let object = value.as_object().ok_or("not an object")?;
    if object.keys().any(|key| !PARTS.contains(&key.as_str())) {
        return Err("unknown part");
    }
    if text(object, "runs")? != "before" {
        return Err("only rules that run before the act exist yet");
    }
    let kinds = texts(object, "kinds")?;
    if kinds.is_empty() || kinds.iter().any(|k| !is_kind(k)) {
        return Err("unknown kind");
    }
    let when = Cond::read(object.get("when").ok_or("no condition")?, catalog)?;
    if !depth_ok(&when) || when.nodes() > MAX_NODES {
        return Err("too deep or too long");
    }
    if when.never() {
        return Err("can never match");
    }
    let outcome = outcome(object.get("outcome").ok_or("no outcome")?, catalog)?;
    if outcome.decision == RiskOutcome::Refuse && kinds.iter().any(|k| refuses_all(&when, k)) {
        return Err("refuses every act of a kind");
    }
    let priority = object.get("priority").and_then(Value::as_u64);
    let priority = priority.and_then(|p| u32::try_from(p).ok());
    let priority = priority
        .filter(|p| (1..=1_000).contains(p))
        .ok_or("priority")?;
    Ok(Rule {
        id: name(object, "id")?,
        pack: name(object, "pack")?,
        kinds,
        types: match object.get("types") {
            Some(_) => texts(object, "types")?,
            None => Vec::new(),
        },
        when,
        unknown_matches: match object.get("when_unknown").map(Value::as_str) {
            None | Some(Some("no_match")) => false,
            Some(Some("match")) => true,
            Some(_) => return Err("when_unknown"),
        },
        outcome,
        reason: name(object, "reason_code")?,
        priority,
        mode: match text(object, "mode")? {
            "silent" => RiskRuleMode::Silent,
            "active" => RiskRuleMode::Active,
            _ => return Err("mode"),
        },
        from: instant(object.get("valid_from"))?.ok_or("valid_from")?,
        until: instant(object.get("valid_until"))?,
        mandatory,
    })
}

fn is_kind(code: &str) -> bool {
    RiskDecisionKind::of(code).is_some()
}

/// Whether the condition holds when nothing but the kind is known.
fn refuses_all(when: &Cond, kind: &str) -> bool {
    let mut facts = Facts::default();
    facts.text("kind", kind);
    when.eval(&facts) == Some(true)
}

fn outcome(value: &Value, catalog: &Catalog) -> Result<Outcome, &'static str> {
    let object = value.as_object().ok_or("outcome")?;
    let known = ["decision", "approval_level", "warning", "queue"];
    if object.keys().any(|key| !known.contains(&key.as_str())) {
        return Err("unknown part of the outcome");
    }
    let decision = RiskOutcome::of(text(object, "decision")?).ok_or("outcome")?;
    if decision == RiskOutcome::Allow {
        return Err("a rule cannot allow");
    }
    let approval = object
        .get("approval_level")
        .map(|v| v.as_str().unwrap_or(""));
    if approval.is_some_and(|a| !["approve", "approve_plus"].contains(&a)) {
        return Err("unknown approval level");
    }
    let warning = object.get("warning").map(|v| v.as_str().unwrap_or(""));
    if warning.is_some_and(|w| !catalog.warnings.iter().any(|known| known == w)) {
        return Err("unknown warning");
    }
    Ok(Outcome {
        decision,
        approval: approval.map(str::to_owned),
        warning: warning.map(str::to_owned),
    })
}

fn text<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, &'static str> {
    object
        .get(key)
        .and_then(Value::as_str)
        .ok_or("a part is missing or has another form")
}

/// A short name of letters, digits and `_`, so that it can be stored and shown to staff.
fn name(object: &Map<String, Value>, key: &str) -> Result<String, &'static str> {
    let text = text(object, key)?;
    let fits = !text.is_empty()
        && text.len() <= 60
        && text.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_');
    if fits {
        Ok(text.to_owned())
    } else {
        Err("a name has another form")
    }
}

fn texts(object: &Map<String, Value>, key: &str) -> Result<Vec<String>, &'static str> {
    let list = object
        .get(key)
        .and_then(Value::as_array)
        .ok_or("a list is missing")?;
    if list.len() > 100 {
        return Err("a list is too long");
    }
    let each = list.iter().map(|v| v.as_str().map(str::to_owned));
    each.collect::<Option<Vec<_>>>()
        .ok_or("a list has another form")
}

fn instant(value: Option<&Value>) -> Result<Option<i64>, &'static str> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let text = value.as_str().ok_or("instant")?;
            // Whole seconds are read too; an instant is kept with milliseconds.
            let whole = text.strip_suffix('Z').filter(|t| t.len() == 19);
            let full = whole.map_or_else(|| text.to_owned(), |t| format!("{t}.000Z"));
            let at = kit_money::Instant::parse(&full).map_err(|_| "instant")?;
            Ok(Some(at.unix_millis()))
        }
    }
}
