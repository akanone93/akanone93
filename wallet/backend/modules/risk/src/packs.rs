// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The delivered rule packs of `risk.md` §17 (`RSK-025`): the rules as data, and their
//! thresholds with defaults and bounds.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::rules::{Catalog, Fault, fault};

const RULES: &str = include_str!("packs.json");

const H: i64 = 3_600;
const D: i64 = 86_400;

/// How a threshold is written: a plain number, or thousandths of `risk.baseAmount`.
#[derive(Clone, Copy)]
enum Unit {
    Plain,
    Money,
}

/// Name, unit, default, least and most.
const THRESHOLDS: &[(&str, Unit, i64, i64, i64)] = &[
    ("takeover.deviceAge", Unit::Plain, D, H, 7 * D),
    ("takeover.deviceAmount", Unit::Money, 500, 0, 5_000),
    ("takeover.deviceAgeLong", Unit::Plain, 3 * D, D, 30 * D),
    ("takeover.recoveryAge", Unit::Plain, 3 * D, D, 30 * D),
    ("takeover.recoverySum", Unit::Money, 2_000, 0, 10_000),
    ("takeover.newPayees", Unit::Plain, 3, 2, 10),
    ("takeover.travelTime", Unit::Plain, 2 * H, 1_800, D),
    ("takeover.failures", Unit::Plain, 5, 3, 20),
    ("pressure.callAmount", Unit::Money, 500, 0, 5_000),
    ("pressure.raiseAge", Unit::Plain, D, H, 3 * D),
    ("pressure.usualRatio", Unit::Plain, 5, 2, 50),
    ("pressure.unusualAmount", Unit::Money, 1_000, 0, 10_000),
    ("pressure.payeeAge", Unit::Plain, 1_800, 300, D),
    ("pressure.suddenRatio", Unit::Plain, 3, 2, 20),
    ("pressure.seriesPayees", Unit::Plain, 3, 2, 10),
    ("pressure.abroadAmount", Unit::Money, 1_000, 0, 10_000),
    ("pressure.shopAge", Unit::Plain, 30 * D, D, 180 * D),
    ("pressure.remoteAmount", Unit::Money, 1_000, 0, 10_000),
    ("pressure.returnTime", Unit::Plain, 3 * D, D, 7 * D),
    ("pressure.reports", Unit::Plain, 1, 1, 5),
    ("pressure.toldTime", Unit::Plain, D, H, 7 * D),
    ("splitting.repeatCount", Unit::Plain, 3, 2, 10),
    ("outlet.distance", Unit::Plain, 1_000, 100, 20_000),
    ("outlet.failedCodes", Unit::Plain, 5, 3, 20),
    ("insider.changedAmount", Unit::Money, 2_000, 0, 20_000),
    ("farm.deviceCount", Unit::Plain, 3, 2, 20),
    ("dormant.quietTime", Unit::Plain, 180 * D, 30 * D, 730 * D),
    ("dormant.dormantAmount", Unit::Money, 500, 0, 10_000),
];

const WARNINGS: &[&str] = &[
    "fake_bank_employee",
    "fake_police",
    "investment",
    "family_emergency",
    "job_or_prize",
    "romance",
    "marketplace_goods",
    "remote_access",
    "wrong_transfer",
];

/// The classes of `sim_class` that `takeover.simClass` can name, from the most recent on.
const SIM_CLASSES: &[&str] = &["under_24h", "under_3d", "under_7d", "under_30d"];

/// What the packs are fitted with.
#[derive(Debug, Clone)]
pub struct Packs {
    /// `risk.baseAmount` in minor units.
    pub base_amount: i64,
    /// The country of the institution.
    pub home_country: String,
    /// `sim.swapCheckRequired`.
    pub sim_check_required: bool,
    /// `risk.packs.takeover.simClass`.
    pub sim_class: String,
    /// `risk.packs.<pack>.<threshold>`: money in thousandths of the base amount.
    pub thresholds: BTreeMap<String, i64>,
}

impl Packs {
    /// The defaults of the document.
    #[must_use]
    pub fn new(base_amount: i64, home_country: &str) -> Self {
        Self {
            base_amount,
            home_country: home_country.to_owned(),
            sim_check_required: true,
            sim_class: "under_3d".to_owned(),
            thresholds: BTreeMap::new(),
        }
    }

    /// What a set of rules may name, with the thresholds of these packs.
    ///
    /// # Errors
    /// A threshold that is unknown or outside its bounds, and a base amount that is not above 0.
    pub fn catalog(&self) -> Result<Catalog, Fault> {
        let known = |name: &String| THRESHOLDS.iter().any(|t| t.0 == name);
        if self.base_amount <= 0 || !self.thresholds.keys().all(known) {
            return Err(fault("set", "unknown threshold or no base amount"));
        }
        let mut thresholds = BTreeMap::new();
        for (name, unit, default, least, most) in THRESHOLDS {
            let value = self.thresholds.get(*name).copied().unwrap_or(*default);
            if !(*least..=*most).contains(&value) {
                return Err(fault(name, "out of bounds"));
            }
            let value = match unit {
                Unit::Plain => value,
                Unit::Money => i128::from(self.base_amount)
                    .checked_mul(i128::from(value))
                    .and_then(|v| v.checked_div(1_000))
                    .and_then(|v| i64::try_from(v).ok())
                    .ok_or(fault(name, "out of bounds"))?,
            };
            thresholds.insert((*name).to_owned(), Value::from(value));
        }
        let place = SIM_CLASSES.iter().position(|c| *c == self.sim_class);
        // `sim.coolingHours` is covered by every class from `under_3d` on.
        let place = place
            .filter(|p| *p >= 1)
            .ok_or(fault("takeover.simClass", "out of bounds"))?;
        let classes: Vec<&str> = SIM_CLASSES
            .iter()
            .take(place.saturating_add(1))
            .copied()
            .collect();
        thresholds.insert("takeover.simClass".to_owned(), json!(classes));
        thresholds.insert("homeCountries".to_owned(), json!([self.home_country]));
        Ok(Catalog {
            thresholds,
            warnings: WARNINGS.iter().map(|w| (*w).to_owned()).collect(),
            ..Catalog::default()
        })
    }

    /// The delivered rules as the text of a rule set.
    ///
    /// # Errors
    /// The delivered text cannot be read.
    pub fn rules(&self) -> Result<String, Fault> {
        let mut rules: Vec<Value> =
            serde_json::from_str(RULES).map_err(|_| fault("set", "not a list of rules"))?;
        if !self.sim_check_required {
            rules.retain(|r| r.get("id") != Some(&json!("takeover_sim_unknown")));
        }
        Ok(Value::from(rules).to_string())
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "a test may stop"
    )]

    use super::*;
    use crate::condition::Facts;
    use crate::rules::RuleSet;

    fn facts(value: &Value) -> Facts {
        let mut facts = Facts::default();
        for (field, value) in value.as_object().unwrap() {
            match value {
                Value::Bool(flag) => facts.flag(field, *flag),
                Value::String(text) => facts.text(field, text),
                number => facts.number(field, number.as_i64().unwrap()),
            }
        }
        facts
    }

    // Verifies: RSK-025.
    #[test]
    fn every_delivered_rule_passes_the_checks_and_its_two_examples() {
        let packs = Packs::new(100_000, "CM");
        let catalog = packs.catalog().unwrap();
        let set = RuleSet::read(1, &packs.rules().unwrap(), "[]", &catalog).unwrap();
        let examples: Value = serde_json::from_str(include_str!("packs_examples.json")).unwrap();
        assert_eq!(set.rules.len(), examples.as_object().unwrap().len());
        for rule in &set.rules {
            let example = &examples[&rule.id];
            let holds = |name: &str| {
                let found = rule.when.eval(&facts(&example[name]));
                found.unwrap_or(rule.unknown_matches)
            };
            assert!(holds("match"), "{} does not match", rule.id);
            assert!(!holds("miss"), "{} matches its other example", rule.id);
        }
    }

    // Verifies: RSK-025, LIM-001.
    #[test]
    fn a_threshold_outside_its_bounds_is_refused() {
        let mut packs = Packs::new(100_000, "CM");
        packs
            .thresholds
            .insert("takeover.deviceAge".to_owned(), 8 * D);
        assert_eq!(packs.catalog().unwrap_err().problem, "out of bounds");
        let mut packs = Packs::new(100_000, "CM");
        packs.sim_class = "under_24h".to_owned();
        assert!(packs.catalog().is_err());
    }
}
