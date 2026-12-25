// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The values of a connector document: settings against the schema of the manifest, limits
//! within §9 and hosts.

use std::net::IpAddr;

use serde_json::Value;

/// The keywords of a schema that are understood; another one is refused, because what it
/// forbids would not be checked.
const KEYWORDS: [&str; 14] = [
    "$schema",
    "title",
    "description",
    "type",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "enum",
    "x-environment",
    "minimum",
    "maximum",
    "minLength",
    "maxLength",
];

/// Whether a value fits a schema of the understood keywords; an object takes no property that
/// the schema does not name.
pub(crate) fn valid(schema: &Value, value: &Value) -> bool {
    let Some(rules) = schema.as_object() else {
        return false;
    };
    if rules.keys().any(|k| !KEYWORDS.contains(&k.as_str())) {
        return false;
    }
    let listed = rules.get("enum").and_then(Value::as_array);
    if listed.is_some_and(|all| !all.contains(value)) {
        return false;
    }
    match (rules.get("type").and_then(Value::as_str), value) {
        (Some("object"), Value::Object(map)) => {
            let properties = rules.get("properties").and_then(Value::as_object);
            let required = rules.get("required").and_then(Value::as_array);
            let present = |name: &Value| name.as_str().is_some_and(|n| map.contains_key(n));
            required.is_none_or(|all| all.iter().all(present))
                && map.iter().all(|(name, value)| {
                    let property = properties.and_then(|p| p.get(name));
                    property.is_some_and(|p| valid(p, value))
                })
        }
        (Some("array"), Value::Array(all)) => rules
            .get("items")
            .is_some_and(|item| all.iter().all(|v| valid(item, v))),
        (Some("string"), Value::String(text)) => {
            let length = u64::try_from(text.chars().count()).unwrap_or(u64::MAX);
            bounded(
                rules.get("minLength"),
                rules.get("maxLength"),
                length.into(),
            )
        }
        (Some("integer"), Value::Number(number)) => {
            let found = number.as_i64().map(i128::from);
            found.is_some_and(|n| bounded(rules.get("minimum"), rules.get("maximum"), n))
        }
        (Some("boolean"), Value::Bool(_)) => true,
        _ => false,
    }
}

fn bounded(low: Option<&Value>, high: Option<&Value>, found: i128) -> bool {
    let number = |v: &Value| v.as_i64().map(i128::from);
    low.is_none_or(|v| number(v).is_some_and(|low| found >= low))
        && high.is_none_or(|v| number(v).is_some_and(|high| found <= high))
}

/// The settings of §9 that an institution sets as one number, with their bounds: times in
/// milliseconds, sizes in bytes. Any other key is refused.
const LIMITS: [(&str, u64, u64); 13] = [
    ("connector.timeout", 10, 120_000),
    ("connector.maxConcurrent", 1, 500),
    ("connector.queueLength", 0, 10_000),
    ("connector.unknownAlertAge", 60_000, 604_800_000),
    ("connector.callbackMaxSize", 16_384, 10_485_760),
    ("connector.clockTolerance", 30_000, 900_000),
    ("connector.matchWait", 10_000, 86_400_000),
    ("connector.fileLateAfter", 300_000, 86_400_000),
    ("connector.fileMaxSize", 1_048_576, 2_147_483_648),
    ("connector.credentialOverlap", 3_600_000, 5_184_000_000),
    ("connector.callRetention", 7_776_000_000, 315_360_000_000),
    ("connector.drainMinimum", 86_400_000, 10_368_000_000),
    ("connector.enquiryFirst", 1, 60_000),
];

/// Whether every value of `limits` is a known key within its bounds; none is fine.
pub(crate) fn limits_within(limits: &Value) -> bool {
    if limits.is_null() {
        return true;
    }
    limits.as_object().is_some_and(|all| {
        all.iter().all(|(key, value)| {
            let bounds = LIMITS.iter().find(|(name, ..)| name == key);
            bounds.is_some_and(|(_, low, high)| {
                value.as_u64().is_some_and(|v| v >= *low && v <= *high)
            })
        })
    })
}

/// Whether a host may be registered: complete, without wildcard, never loopback, link-local or
/// unspecified, and a private address only if marked so.
pub(crate) fn host_allowed(host: &str, private: bool) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':');
    if host.is_empty() || !host.chars().all(plain) || host.starts_with('.') {
        return false;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            let never = ip.is_loopback() || ip.is_link_local() || ip.is_unspecified();
            !never && (private || !ip.is_private())
        }
        Ok(IpAddr::V6(ip)) => {
            let never = ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unicast_link_local()
                || ip.to_ipv4_mapped().is_some();
            !never && (private || !ip.is_unique_local())
        }
        // A name with one label, or made of digits only, is not complete.
        Err(_) => {
            host.contains('.')
                && !host.contains(':')
                && !host.ends_with('.')
                && host.chars().any(|c| c.is_ascii_alphabetic())
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{host_allowed, limits_within, valid};

    // Verifies: CNX-074.
    #[test]
    fn hosts_are_complete_and_private_ones_marked() {
        for host in ["example.org", "files.example.org", "192.0.2.1"] {
            assert!(host_allowed(host, false), "{host}");
        }
        for host in [
            "*.example.org",
            "localhost",
            "127.0.0.1",
            "169.254.169.254",
            "::1",
            "0.0.0.0",
            "a b.example",
            "user@example.org",
            "2130706433",
            "::ffff:10.0.0.1",
        ] {
            assert!(!host_allowed(host, true), "{host}");
        }
        assert!(!host_allowed("10.0.0.1", false));
        assert!(host_allowed("10.0.0.1", true));
    }

    // Verifies: CNX-101.
    #[test]
    fn settings_and_limits_are_checked_and_the_unknown_is_refused() {
        let schema = json!({"type": "object", "required": ["code"], "properties":
            {"code": {"type": "string", "maxLength": 3}, "n": {"type": "integer",
            "minimum": 1}}});
        assert!(valid(&schema, &json!({"code": "ab", "n": 1})));
        for wrong in [
            json!({}),
            json!({"code": "abcd"}),
            json!({"code": "a", "n": 0}),
            json!({"code": "a", "other": 1}),
            json!(null),
        ] {
            assert!(!valid(&schema, &wrong), "{wrong}");
        }
        assert!(!valid(
            &json!({"type": "string", "pattern": "a"}),
            &json!("a")
        ));
        assert!(limits_within(&json!({"connector.timeout": 10})));
        assert!(!limits_within(&json!({"connector.timeout": 9})));
        assert!(!limits_within(&json!({"connector.anything": 9})));
    }
}
