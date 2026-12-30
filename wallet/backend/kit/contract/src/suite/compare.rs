// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Compares an answer with its sample.

use std::collections::BTreeSet;

use serde_json::Value;

/// Compares an answer with its sample, but for the places that differ from run to run.
pub(super) fn same(wanted: &Value, mut given: Value, varies: &[String]) -> Result<(), String> {
    let mut wanted = wanted.clone();
    for path in varies {
        let steps: Vec<&str> = path.split('.').collect();
        if !cut(&mut given, &steps) || !cut(&mut wanted, &steps) {
            return Err(format!("{path} is absent"));
        }
    }
    match difference(&wanted, &given) {
        None => Ok(()),
        Some(path) => Err(format!("the answer differs from the sample at {path}")),
    }
}

/// The path of the first difference, without any value.
fn difference(wanted: &Value, given: &Value) -> Option<String> {
    let inside = |step: String, inner: String| match inner.as_str() {
        "" => step,
        _ => format!("{step}.{inner}"),
    };
    match (wanted, given) {
        (Value::Object(wanted), Value::Object(given)) => {
            let steps: BTreeSet<&String> = wanted.keys().chain(given.keys()).collect();
            steps.into_iter().find_map(|step| {
                let (Some(wanted), Some(given)) = (wanted.get(step), given.get(step)) else {
                    return Some(step.clone());
                };
                Some(inside(step.clone(), difference(wanted, given)?))
            })
        }
        (Value::Array(wanted), Value::Array(given)) if wanted.len() == given.len() => {
            let mut places = wanted.iter().zip(given).enumerate();
            places.find_map(|(place, (wanted, given))| {
                Some(inside(place.to_string(), difference(wanted, given)?))
            })
        }
        _ => (wanted != given).then(String::new),
    }
}

/// Removes the value at a path and says whether it was there in every entry.
fn cut(value: &mut Value, steps: &[&str]) -> bool {
    match (value, steps) {
        (Value::Object(object), [last]) => object.remove(*last).is_some(),
        (Value::Object(object), [first, rest @ ..]) => {
            object.get_mut(*first).is_some_and(|inner| cut(inner, rest))
        }
        (Value::Array(items), ["*", rest @ ..]) if !items.is_empty() => {
            let mut all = true;
            for item in items {
                all &= cut(item, rest);
            }
            all
        }
        _ => false,
    }
}
