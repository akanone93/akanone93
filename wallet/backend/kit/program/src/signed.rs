// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The complete content that staff sign for an operation (proofs.md §4): the request itself in
//! canonical form. Every member is a text or a list of texts; a member inside another one is
//! named by its path, such as `amount.minorUnits` or `checks.0.passed`. Two requests with one
//! form mean the same, because every field of an operation has one type.

use kit_contract::{PLAIN_MEMBERS, Value};
use proofs::{Object, Value as Member};
use serde_json::Map;

/// The longest form.
const LONGEST: usize = 64 * 1024;
/// How deep members stand inside each other.
const DEEPEST: usize = 8;

fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Bool(mark) => Some(mark.to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

fn add(form: &mut Object, path: &str, value: &Value, depth: usize) -> Option<()> {
    let depth = depth.checked_sub(1)?;
    match value {
        Value::Object(members) => members_of(form, path, members, depth),
        Value::Array(list) if list.first().is_some_and(Value::is_object) => {
            for (place, one) in list.iter().enumerate() {
                // A list holds one type.
                one.as_object()?;
                add(form, &format!("{path}.{place}"), one, depth)?;
            }
            Some(())
        }
        Value::Array(list) => {
            let texts: Option<Vec<String>> = list.iter().map(text).collect();
            form.put(path, Member::List(texts?)).ok()
        }
        value => form.put(path, Member::Text(text(value)?)).ok(),
    }
}

fn members_of(
    form: &mut Object,
    path: &str,
    members: &Map<String, Value>,
    depth: usize,
) -> Option<()> {
    if members.is_empty() && !path.is_empty() {
        return None;
    }
    for (name, value) in members {
        if name.is_empty() || name.contains('.') {
            return None;
        }
        let path = if path.is_empty() {
            name.clone()
        } else {
            format!("{path}.{name}")
        };
        add(form, &path, value, depth)?;
    }
    Some(())
}

/// The form of a request. Nothing for a request with an empty member, which would mean the same
/// as one without it, and for what is no request.
#[must_use]
pub fn form(request: &Value) -> Option<String> {
    let mut form = Object::new();
    members_of(&mut form, "", request.as_object()?, DEEPEST)?;
    let form = form.write();
    (form.len() <= LONGEST).then_some(form)
}

/// Whether a member of this operation is a mark or a number in JSON.
fn plain(operation: &str, path: &str) -> bool {
    let row = PLAIN_MEMBERS.binary_search_by(|(name, _)| (*name).cmp(operation));
    let row = row.ok().and_then(|place| PLAIN_MEMBERS.get(place));
    let place = |step: &str| !step.is_empty() && step.bytes().all(|b| b.is_ascii_digit());
    let steps: Vec<&str> = path.split('.').collect();
    let same = |member: &&&str| {
        let named: Vec<&str> = member.split('.').collect();
        named.len() == steps.len()
            && named
                .iter()
                .zip(&steps)
                .all(|(name, step)| name == step || *name == "*" && place(step))
    };
    row.is_some_and(|(_, members)| members.iter().any(|member| same(&member)))
}

/// The place in `held` that the steps name, made where it is missing. A step of digits is the
/// next place of a list.
fn at<'a>(held: &'a mut Value, steps: &[&str]) -> Option<&'a mut Value> {
    let Some((step, rest)) = steps.split_first() else {
        return Some(held);
    };
    let next = if let Ok(place) = step.parse::<usize>() {
        if held.is_null() {
            *held = Value::Array(Vec::new());
        }
        let list = held.as_array_mut()?;
        if place == list.len() {
            list.push(Value::Null);
        }
        list.get_mut(place)?
    } else {
        if held.is_null() {
            *held = Value::Object(Map::new());
        }
        held.as_object_mut()?
            .entry((*step).to_owned())
            .or_insert(Value::Null)
    };
    at(next, rest)
}

/// The order in which the places of a list stand: as numbers, not as texts.
fn order(path: &str) -> Vec<(u32, &str)> {
    let steps = path.split('.');
    steps
        .map(|step| (step.parse().unwrap_or(0), step))
        .collect()
}

/// The request of this operation whose form this is; nothing for a text that is none. What is
/// made here has exactly this form again.
#[must_use]
pub fn request(operation: &str, written: &[u8]) -> Option<Value> {
    // Checked as canonical first, then read as the JSON that it is.
    Object::read(written, LONGEST).ok()?;
    let object: Map<String, Value> = serde_json::from_slice(written).ok()?;
    let mut members: Vec<(&String, &Value)> = object.iter().collect();
    members.sort_by_key(|(path, _)| order(path));
    let mut found = Value::Object(Map::new());
    for (path, member) in members {
        let steps: Vec<&str> = path.split('.').collect();
        let (place, as_is) = (at(&mut found, &steps)?, plain(operation, path));
        if !place.is_null() {
            return None;
        }
        *place = match member.as_str().filter(|_| as_is) {
            Some(text) => match serde_json::from_str(text).ok()? {
                value @ (Value::Bool(_) | Value::Number(_)) => value,
                _ => return None,
            },
            None => member.clone(),
        };
    }
    (form(&found)?.as_bytes() == written).then_some(found)
}

#[cfg(test)]
#[path = "signed_tests.rs"]
mod tests;
