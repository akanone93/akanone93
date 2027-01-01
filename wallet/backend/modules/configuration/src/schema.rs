// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The JSON Schema of each kind (CFG-001). The schemas use a small part of the standard; a
//! keyword outside that part is a fault, never ignored.

use serde_json::{Map, Value};

/// The version of the schemas of this program.
pub(crate) const SCHEMA_VERSION: u32 = 1;

/// The schema of a kind; nothing for a kind that this program cannot check.
#[must_use]
pub(crate) fn schema(kind: &str) -> Option<Value> {
    let text = match kind {
        "institution" => include_str!("../schemas/institution.json"),
        "brand" => include_str!("../schemas/brand.json"),
        "calendar" => include_str!("../schemas/calendar.json"),
        "products" => include_str!("../schemas/products.json"),
        "features" => include_str!("../schemas/features.json"),
        "residency" => include_str!("../schemas/residency.json"),
        "fees" => include_str!("../schemas/fees.json"),
        "commission" => include_str!("../schemas/commission.json"),
        "limits" => include_str!("../schemas/limits.json"),
        "rates" => include_str!("../schemas/rates.json"),
        "agent_classes" => include_str!("../schemas/agent_classes.json"),
        "billers" => include_str!("../schemas/billers.json"),
        "card_products" => include_str!("../schemas/card_products.json"),
        "savings_products" => include_str!("../schemas/savings_products.json"),
        "loan_products" => include_str!("../schemas/loan_products.json"),
        "merchant_categories" => include_str!("../schemas/merchant_categories.json"),
        "message_rules" => include_str!("../schemas/message_rules.json"),
        "releases" => include_str!("../schemas/releases.json"),
        "terms" => include_str!("../schemas/terms.json"),
        "connectors" => include_str!("../schemas/connectors.json"),
        "reports" => include_str!("../schemas/reports.json"),
        "staff_queues" => include_str!("../schemas/staff_queues.json"),
        "retention" => include_str!("../schemas/retention.json"),
        "help" => include_str!("../schemas/help.json"),
        _ => return None,
    };
    serde_json::from_str(text).ok()
}

/// Every place of the value that does not fit the schema, as a dotted path.
#[must_use]
pub(crate) fn faults(schema: &Value, value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    visit(schema, value, "", &mut found);
    found
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

fn visit(schema: &Value, value: &Value, path: &str, found: &mut Vec<String>) {
    let Some(rules) = schema.as_object() else {
        found.push(join(path, "schema"));
        return;
    };
    let fits = rules.iter().all(|(word, rule)| keeps(word, rule, value));
    if !fits {
        found.push(if path.is_empty() {
            "document".to_owned()
        } else {
            path.to_owned()
        });
    }
    match value {
        Value::Object(members) => object(rules, members, path, found),
        Value::Array(items) => {
            if let Some(each) = rules.get("items") {
                for (place, item) in items.iter().enumerate() {
                    visit(each, item, &join(path, &place.to_string()), found);
                }
            }
        }
        _ => {}
    }
}

fn object(
    rules: &Map<String, Value>,
    members: &Map<String, Value>,
    path: &str,
    found: &mut Vec<String>,
) {
    let required = rules.get("required").and_then(Value::as_array);
    for name in required.into_iter().flatten().filter_map(Value::as_str) {
        if !members.contains_key(name) {
            found.push(join(path, name));
        }
    }
    let known = rules.get("properties").and_then(Value::as_object);
    let other = rules.get("additionalProperties");
    for (name, member) in members {
        match known.and_then(|k| k.get(name)).or(other) {
            Some(Value::Bool(false)) | None => found.push(join(path, name)),
            // The content is checked by the module that owns it.
            Some(Value::Bool(true)) => {}
            Some(rule) => visit(rule, member, &join(path, name), found),
        }
    }
}

/// Whether the value keeps the rule of one keyword. The keywords for members and items are
/// followed by [`visit`].
fn keeps(word: &str, rule: &Value, value: &Value) -> bool {
    let length = value.as_str().map(|t| t.chars().count());
    let count = |n: Option<usize>| n.and_then(|n| u64::try_from(n).ok());
    let bound = rule.as_u64();
    match word {
        "type" => match rule.as_str() {
            Some("object") => value.is_object(),
            Some("array") => value.is_array(),
            Some("string") => value.is_string(),
            Some("integer") => value.is_i64(),
            Some("boolean") => value.is_boolean(),
            _ => false,
        },
        "enum" => rule.as_array().is_some_and(|all| all.contains(value)),
        "minLength" => count(length).is_none_or(|n| bound.is_some_and(|b| n >= b)),
        "maxLength" => count(length).is_none_or(|n| bound.is_some_and(|b| n <= b)),
        "maxItems" => {
            count(value.as_array().map(Vec::len)).is_none_or(|n| bound.is_some_and(|b| n <= b))
        }
        "minimum" => value
            .as_i64()
            .is_none_or(|n| rule.as_i64().is_some_and(|b| n >= b)),
        "maximum" => value
            .as_i64()
            .is_none_or(|n| rule.as_i64().is_some_and(|b| n <= b)),
        "properties" | "required" | "additionalProperties" | "items" | "title" => true,
        _ => false,
    }
}
