// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form of `cases.json`: samples for the suite, and the script of a fake.
//!
//! The file is a list of cases, or an object with `cases` and with `objects`: values by name.
//! `{ "$": "a wallet", "state": "closed" }` stands for the object `a wallet` with another state.

use kit_errors::{RecordId, ToRead};
use kit_ids::MovementId;
use serde::Deserialize;
use serde_json::Value;

use crate::{Approval, Object};

/// How deep a named object can refer to others.
const DEPTH: usize = 8;

/// One request with the answer, the refusal or the unknown result it gets.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Case {
    /// What the case shows, for messages of a test.
    pub(crate) name: String,
    /// The operation without the package.
    pub(crate) operation: String,
    /// The situation before the request; empty for the ordinary one.
    #[serde(default)]
    pub(crate) given: String,
    /// The word of the caller; the first of the declaration if absent.
    #[serde(default)]
    pub(crate) caller: Option<String>,
    /// What the caller shows, such as `approve+` or `four-eyes+reason`; the lightest approval
    /// of the declaration if absent.
    #[serde(default)]
    pub(crate) approval: Option<String>,
    /// Whether the request names an object of somebody else.
    #[serde(default)]
    pub(crate) foreign: bool,
    /// The request; in a script an absent one stands for every request.
    #[serde(default)]
    pub(crate) request: Option<Value>,
    #[serde(default)]
    pub(crate) answer: Option<Value>,
    #[serde(default)]
    pub(crate) refusal: Option<RefusalCase>,
    #[serde(default)]
    pub(crate) unknown: Option<UnknownCase>,
    /// Paths of the answer that differ from run to run, such as `account.id`. A `*` stands for
    /// every entry of a list.
    #[serde(default)]
    #[cfg_attr(
        not(feature = "suite"),
        expect(dead_code, reason = "only the suite reads it")
    )]
    pub(crate) varies: Vec<String>,
}

impl Case {
    /// The words of its approval, if it names one.
    pub(crate) fn approval(&self) -> Option<Vec<Approval>> {
        self.approval.as_deref().and_then(Approval::set)
    }
}

/// An expected refusal.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RefusalCase {
    /// The code `WLT-NNNN`.
    pub(crate) code: String,
    /// The values of the error.
    #[serde(default)]
    pub(crate) values: Object,
}

/// An expected unknown result.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct UnknownCase {
    /// `WLT-0011` or `WLT-1604`.
    pub(crate) code: String,
    /// The movement whose state tells later what happened.
    #[serde(default)]
    pub(crate) movement_id: Option<String>,
    /// The record that tells it, for a step that belongs to no movement.
    #[serde(default)]
    pub(crate) record_id: Option<String>,
}

impl UnknownCase {
    /// What has to be read; nothing unless the case names exactly one, in its right form.
    pub(crate) fn to_read(&self) -> Option<ToRead> {
        match (&self.movement_id, &self.record_id) {
            (Some(movement), None) => MovementId::parse(movement).ok().map(ToRead::from),
            (None, Some(record)) => RecordId::parse(record).map(ToRead::from),
            _ => None,
        }
    }
}

/// Puts the named objects in the place of their references.
fn resolve(value: &mut Value, objects: &Object, depth: usize) -> Result<(), String> {
    if let Value::Object(members) = value
        && let Some(name) = members.remove("$")
    {
        let named = name.as_str().and_then(|name| objects.get(name));
        let Some(Value::Object(named)) = named else {
            return Err(format!("no object {name}"));
        };
        let deeper = depth.checked_sub(1);
        let deeper = deeper.ok_or_else(|| format!("{name} refers to itself"))?;
        let mut whole = Value::Object(named.clone());
        resolve(&mut whole, objects, deeper)?;
        if let Value::Object(mut whole) = whole {
            whole.append(members);
            *members = whole;
        }
    }
    match value {
        Value::Object(members) => {
            let mut inner = members.values_mut();
            inner.try_for_each(|member| resolve(member, objects, depth))
        }
        Value::Array(items) => {
            let mut items = items.iter_mut();
            items.try_for_each(|item| resolve(item, objects, depth))
        }
        _ => Ok(()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    objects: Object,
    cases: Value,
}

fn fault(case: &Case) -> Option<&'static str> {
    let ends = [
        case.answer.is_some(),
        case.refusal.is_some(),
        case.unknown.is_some(),
    ];
    if ends.iter().filter(|end| **end).count() != 1 {
        return Some("needs an answer, a refusal or an unknown result");
    }
    if case.approval.is_some() && case.approval().is_none() {
        return Some("the approval has an unknown word");
    }
    (case.foreign && case.refusal.is_none()).then_some("a foreign object must be refused")
}

/// Reads the cases and refuses one that has not exactly one end.
pub(crate) fn read(text: &str) -> Result<Vec<Case>, String> {
    let whole: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let File { objects, mut cases } = if whole.is_array() {
        File {
            objects: Object::new(),
            cases: whole,
        }
    } else {
        File::deserialize(whole).map_err(|e| e.to_string())?
    };
    resolve(&mut cases, &objects, DEPTH)?;
    let cases = Vec::<Case>::deserialize(cases).map_err(|e| e.to_string())?;
    let wrong = |case: &Case| fault(case).map(|fault| format!("{}: {fault}", case.name));
    match cases.iter().find_map(wrong) {
        Some(fault) => Err(fault),
        None => Ok(cases),
    }
}
