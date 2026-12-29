// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rules as data (`risk.md` §4.4): read strictly, checked, and evaluated without any code of the
//! institution. The work of one evaluation is bounded by the limits below.

use crate::DecideRequest;
use kit_ids::Instant;
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::condition::{Cond, Facts, depth_ok};
use crate::{RiskDecisionKind, RiskOutcome, RiskRuleMode};

/// The limits of a rule set, as the settings `risk.ruleSetMaxBytes`, `risk.ruleMaxCount`,
/// `risk.ruleMaxConditions` and `risk.ruleListMax` give them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleLimits {
    /// The largest text of a rule set.
    pub bytes: usize,
    /// The most rules of one set.
    pub rules: usize,
    /// The most conditions of one rule.
    pub conditions: usize,
    /// The most values of one list.
    pub list: usize,
}

impl Default for RuleLimits {
    fn default() -> Self {
        Self {
            bytes: 262_144,
            rules: 500,
            conditions: 64,
            list: 100,
        }
    }
}

impl RuleLimits {
    /// No setting goes beyond the widest value of the document.
    fn bounded(self) -> Self {
        Self {
            bytes: self.bytes.min(1_048_576),
            rules: self.rules.min(2_000),
            conditions: self.conditions.min(128),
            list: self.list.min(500),
        }
    }
}

/// The values that a probe of a rule takes at most.
const MAX_PROBES: usize = 10_000;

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
    /// The limits of a set.
    pub limits: RuleLimits,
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

/// How often a rule that watches completed movements runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grain {
    Hourly,
    Daily,
}

impl Grain {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Hourly => "hourly",
            Self::Daily => "daily",
        }
    }

    pub(crate) const fn seconds(self) -> i64 {
        match self {
            Self::Hourly => 3_600,
            Self::Daily => 86_400,
        }
    }
}

/// One rule, before the act or over completed movements.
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
    /// For a rule that watches: how often, and the kind of case of its alerts.
    pub(crate) alert: Option<(Grain, String)>,
}

impl Rule {
    /// Whether the rule runs before this act now.
    pub(crate) fn applies(&self, request: &DecideRequest, now: Instant) -> bool {
        let kind = request.r#type.as_ref().map_or("", |c| c.as_str());
        let now = now.unix_millis();
        self.alert.is_none()
            && self.kinds.iter().any(|k| k == request.kind.code())
            && (self.types.is_empty() || self.types.iter().any(|t| t == kind))
            && self.from <= now
            && self.until.is_none_or(|until| now < until)
    }

    /// Whether the rule examines the period that ends at this moment.
    pub(crate) fn watches(&self, grain: Grain, end: i64) -> bool {
        let own = self.alert.as_ref().is_some_and(|a| a.0 == grain);
        own && self.mode == RiskRuleMode::Active
            && self.from < end
            && self.until.is_none_or(|until| end <= until)
    }

    /// Whether both say the same in every part.
    pub(crate) fn same(&self, other: &Self) -> bool {
        format!("{self:?}") == format!("{other:?}")
    }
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
        if rules.len() > catalog.limits.bounded().rules {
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
    if text.len() > catalog.limits.bounded().bytes {
        return Err(fault("set", "too large"));
    }
    let values: Vec<Value> =
        serde_json::from_str(text).map_err(|_| fault("set", "not a list of rules"))?;
    if values.len() > catalog.limits.bounded().rules {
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
    let grain = match text(object, "runs")? {
        "before" => None,
        "hourly" => Some(Grain::Hourly),
        "daily" => Some(Grain::Daily),
        _ => return Err("unknown time to run"),
    };
    let most = catalog.limits.bounded().list;
    let kinds = texts(object, "kinds", most)?;
    if kinds.is_empty() || kinds.iter().any(|k| !is_kind(k)) {
        return Err("unknown kind");
    }
    let when = Cond::read(object.get("when").ok_or("no condition")?, catalog)?;
    if !depth_ok(&when) || when.nodes() > catalog.limits.bounded().conditions {
        return Err("too deep or too long");
    }
    if when.never() {
        return Err("can never match");
    }
    let given = object.get("outcome").ok_or("no outcome")?;
    let (outcome, alert) = match grain {
        None => (outcome(given, catalog)?, None),
        Some(grain) => (watching(&when)?, Some((grain, alert_kind(given)?))),
    };
    // Naming types narrows a rule; it never allows it to refuse everything of them.
    if outcome.decision == RiskOutcome::Refuse && kinds.iter().any(|k| refuses_all(&when, k)) {
        return Err("refuses every act of a kind");
    }
    let priority = priority(object)?;
    Ok(Rule {
        id: name(object, "id")?,
        pack: name(object, "pack")?,
        kinds,
        types: match object.get("types") {
            Some(_) => texts(object, "types", most)?,
            None => Vec::new(),
        },
        when,
        unknown_matches: unknown_matches(object.get("when_unknown"))?,
        outcome,
        reason: name(object, "reason_code")?,
        priority,
        mode: mode(text(object, "mode")?)?,
        from: instant(object.get("valid_from"))?.ok_or("valid_from")?,
        until: instant(object.get("valid_until"))?,
        mandatory,
        alert,
    })
}

fn priority(object: &serde_json::Map<String, Value>) -> Result<u32, &'static str> {
    let priority = object.get("priority").and_then(Value::as_u64);
    let priority = priority.and_then(|p| u32::try_from(p).ok());
    priority
        .filter(|p| (1..=1_000).contains(p))
        .ok_or("priority")
}

fn unknown_matches(given: Option<&Value>) -> Result<bool, &'static str> {
    match given.map(Value::as_str) {
        None | Some(Some("no_match")) => Ok(false),
        Some(Some("match")) => Ok(true),
        Some(_) => Err("when_unknown"),
    }
}

fn mode(word: &str) -> Result<RiskRuleMode, &'static str> {
    match word {
        "silent" => Ok(RiskRuleMode::Silent),
        "active" => Ok(RiskRuleMode::Active),
        _ => Err("mode"),
    }
}

/// A rule that watches knows only signals of the owner of money; another field would
/// never be known, so it would never match.
fn watching(when: &Cond) -> Result<Outcome, &'static str> {
    let mut fields = Vec::new();
    when.fields(&mut fields);
    let owned =
        |f: &&str| crate::signals::signal(f).is_some_and(|s| s.per == crate::signals::Per::Owner);
    if !fields.iter().all(owned) {
        return Err("a field that a rule over completed movements does not know");
    }
    Ok(Outcome {
        decision: RiskOutcome::Allow,
        approval: None,
        warning: None,
    })
}

/// The kind of case of the alerts of a rule that watches.
fn alert_kind(outcome: &Value) -> Result<String, &'static str> {
    let object = outcome.as_object().filter(|o| o.len() == 1);
    let kind = object.and_then(|o| o.get("alert")).and_then(Value::as_str);
    kind.filter(|k| ["aml", "fraud", "insider"].contains(k))
        .map(str::to_owned)
        .ok_or("outcome")
}

fn is_kind(code: &str) -> bool {
    RiskDecisionKind::of(code).is_some()
}

/// Whether the rule matches every act of the kind: the condition holds when only the kind
/// is known, or for every value that any of its tests tells apart. A condition with too many
/// such values to try is taken as one that does.
fn refuses_all(when: &Cond, kind: &str) -> bool {
    let mut probes = when.probes();
    probes.remove("kind");
    let mut all = Facts::default();
    all.text("kind", kind);
    if when.eval(&all) == Some(true) {
        return true;
    }
    let count = probes
        .values()
        .try_fold(1_usize, |n, values| n.checked_mul(values.len()));
    if count.is_none_or(|n| n > MAX_PROBES) {
        return true;
    }
    let mut sets = vec![all];
    for (field, values) in probes {
        sets = sets
            .iter()
            .flat_map(|set| {
                values.iter().map(|value| {
                    let mut set = set.clone();
                    set.0.insert(field.clone(), value.clone());
                    set
                })
            })
            .collect();
    }
    sets.iter().all(|facts| when.eval(facts) == Some(true))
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

fn texts(object: &Map<String, Value>, key: &str, most: usize) -> Result<Vec<String>, &'static str> {
    let list = object
        .get(key)
        .and_then(Value::as_array)
        .ok_or("a list is missing")?;
    if list.len() > most {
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
