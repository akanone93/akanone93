// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A call without a person (`ARC-088`): the receiving part returns only the fields registered
//! for the purpose, counts them, and refuses above the rate of the purpose.

use std::num::NonZeroU32;
use std::time::Duration;

use kit_contract::{Caller, Module, Object, Principal, Value};
use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::count::{Counter, Window};

/// The modules of the vault, whose answers are about persons: every call without a person to
/// them needs a rule.
const VAULT: [&str; 5] = ["party", "consent", "identity", "onboarding", "staff"];
/// Open to every module by the module map; it answers with a relation and its end alone.
const OPEN: &str = "party.CheckRight";

/// The standard rate: calls that one module makes for one purpose in a minute (W-0037, Q-02).
const STANDARD: u32 = 600;
/// The same where the answer is about persons.
const PERSONAL: u32 = 60;

/// What one module gets from one operation for one of its purposes.
#[derive(Clone, Debug)]
pub struct Rule {
    /// The module that calls.
    pub caller: Module,
    /// The operation that is called.
    pub operation: &'static str,
    /// Its purpose: one of its own operations.
    pub purpose: &'static str,
    /// The members of the answer that are returned, a member inside another as `data.phone`.
    pub fields: Vec<String>,
    /// The most records in a minute, over all instances.
    pub per_minute: u32,
}

/// Why a call without a person is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurposeRefusal {
    /// Not a module without a person, or no rule for its purpose.
    Unknown,
    /// A field that the rule does not register.
    Field,
    /// Above the rate.
    Rate(Duration),
}

impl From<PurposeRefusal> for GeneralError {
    /// `WLT-0005`, or `WLT-0009` above the rate.
    fn from(refusal: PurposeRefusal) -> Self {
        match refusal {
            PurposeRefusal::Unknown | PurposeRefusal::Field => Self::NotAllowed,
            PurposeRefusal::Rate(after) => Self::TooManyRequests { after },
        }
    }
}

/// The registered purposes of one receiving part.
pub struct Purposes {
    rules: Vec<Rule>,
    instances: NonZeroU32,
    counted: Counter<(Module, &'static str, &'static str)>,
}

fn named(operation: &str) -> Option<&'static str> {
    let all = Module::ALL.iter().flat_map(|module| module.purposes());
    all.copied().find(|name| *name == operation)
}

impl Purposes {
    /// Whether a call without a person to this operation needs a rule in a part without any:
    /// every operation of the vault.
    #[must_use]
    pub fn needs_rule(operation: &str) -> bool {
        let package = operation.split_once('.').map(|(package, _)| package);
        operation != OPEN && package.is_some_and(|package| VAULT.contains(&package))
    }

    /// Whether a call without a person to this operation is held to the rules: an operation of
    /// the vault, and one that a rule names.
    #[must_use]
    pub fn governs(&self, operation: &str) -> bool {
        Self::needs_rule(operation) || self.rules.iter().any(|r| r.operation == operation)
    }

    /// Nothing for a rule whose purpose its module does not have, without fields, with a rate
    /// below one for each instance, or that stands twice.
    #[must_use]
    pub fn new(rules: Vec<Rule>, instances: NonZeroU32) -> Option<Self> {
        let of = |r: &Rule| (r.caller, r.operation, r.purpose);
        let sound = rules.iter().enumerate().all(|(place, rule)| {
            let mut later = rules.iter().skip(place.saturating_add(1));
            !later.any(|other| of(other) == of(rule))
                && !rule.fields.is_empty()
                && rule.per_minute >= instances.get()
                && rule.caller.purposes().contains(&rule.purpose)
        });
        let keys = rules.len().max(1);
        sound.then(|| Self {
            rules,
            instances,
            counted: Counter::new(keys),
        })
    }

    /// The rules of a file: first `instances <number>`, then one line for each rule,
    /// `<operation> <module> <purpose> <records per minute> <field,field>`. Nothing if one line
    /// cannot be read. Instead of a number the rate may be `standard`: 60 for an operation of the
    /// vault and 600 for any other. A higher number is the decision of two persons; the program
    /// raises none by itself.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines().filter(|line| !line.is_empty());
        let instances = lines.next()?.strip_prefix("instances ")?.parse().ok()?;
        let rules = lines.map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            let [operation, caller, purpose, rate, fields] = words.as_slice() else {
                return None;
            };
            let mut modules = Module::ALL.iter().copied();
            let personal = Self::needs_rule(operation);
            let standard = if personal { PERSONAL } else { STANDARD };
            let rate = match *rate {
                "standard" => Some(standard),
                number => number.parse().ok(),
            };
            let fields: Vec<String> = fields.split(',').map(str::to_owned).collect();
            Some(Rule {
                caller: modules.find(|module| module.name() == *caller)?,
                operation: named(operation)?,
                purpose: named(purpose)?,
                per_minute: rate?,
                fields: (!fields.iter().any(String::is_empty)).then_some(fields)?,
            })
        });
        Self::new(rules.collect::<Option<Vec<_>>>()?, instances)
    }

    fn rule(&self, principal: &Principal, operation: &str) -> Result<&Rule, PurposeRefusal> {
        let without_person = principal.caller() == Caller::System && principal.party().is_none();
        let asked = principal.calling_module().zip(principal.purpose());
        asked
            .filter(|_| without_person)
            .and_then(|(module, purpose)| {
                let own = |r: &&Rule| {
                    r.caller == module && r.purpose == purpose && r.operation == operation
                };
                self.rules.iter().find(own)
            })
            .ok_or(PurposeRefusal::Unknown)
    }

    fn count(&self, rule: &Rule, records: u32, now: Instant) -> Result<(), PurposeRefusal> {
        let share = rule.per_minute.checked_div(self.instances.get());
        let window = Window {
            limit: share.unwrap_or(0),
            span: Duration::from_secs(60),
        };
        let key = (rule.caller, rule.purpose, rule.operation);
        self.counted
            .take(&key, window, records, now)
            .map_err(PurposeRefusal::Rate)
    }

    /// Admits a call for `records` records and returns what it gets of each. Each instance
    /// counts its share of the rate.
    ///
    /// # Errors
    /// See [`PurposeRefusal`].
    pub fn admit(
        &self,
        principal: &Principal,
        operation: &str,
        records: u32,
        now: Instant,
    ) -> Result<Granted, PurposeRefusal> {
        let rule = self.rule(principal, operation)?;
        self.count(rule, records, now)?;
        Ok(Granted(rule.fields.clone()))
    }

    /// [`Purposes::admit`] for a call that names its fields: one field too many refuses the
    /// whole call.
    ///
    /// # Errors
    /// See [`PurposeRefusal`].
    pub fn ask(
        &self,
        principal: &Principal,
        operation: &str,
        fields: &[&str],
        records: u32,
        now: Instant,
    ) -> Result<Granted, PurposeRefusal> {
        let rule = self.rule(principal, operation)?;
        let registered = |field: &&str| rule.fields.iter().any(|known| known == field);
        if fields.is_empty() || !fields.iter().all(registered) {
            return Err(PurposeRefusal::Field);
        }
        self.count(rule, records.max(1), now)?;
        Ok(Granted(fields.iter().map(|f| (*f).to_owned()).collect()))
    }
}

/// The fields that an admitted call gets.
#[derive(Debug, PartialEq, Eq)]
pub struct Granted(Vec<String>);

/// Keeps the members of `object` that are named, or hold one that is named.
fn keep_under(fields: &[String], object: &mut Object, under: &str) {
    object.retain(|name, value| {
        let path = format!("{under}{name}");
        if fields.contains(&path) {
            return true;
        }
        let inner = format!("{path}.");
        if !fields.iter().any(|field| field.starts_with(&inner)) {
            return false;
        }
        match value {
            Value::Object(object) => keep_under(fields, object, &inner),
            Value::Array(all) => all.retain_mut(|one| match one {
                Value::Object(object) => {
                    keep_under(fields, object, &inner);
                    true
                }
                _ => false,
            }),
            _ => return false,
        }
        true
    });
}

impl Granted {
    /// Removes every member that the call may not get.
    pub fn keep(&self, record: &mut Object) {
        keep_under(&self.0, record, "");
    }
}
