// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Strict reading of documents and their canonical bytes (CFG-001, RFC 8785).
//!
//! A document may come from a hostile portal, so duplicate members, fractions, numbers that
//! another reader would round, deep nesting and large sizes are refused.

use core::fmt;

use serde::de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

/// Longest document in bytes.
pub const MAX_BYTES: usize = 262_144;
/// Deepest nesting of objects and lists.
pub const MAX_DEPTH: u8 = 16;
/// Longest list or object.
const MAX_ENTRIES: usize = 1_000;
/// Largest whole number that every reader of JSON keeps exactly.
const MAX_NUMBER: i64 = 9_007_199_254_740_991;

/// Reads a document; nothing for every form that is not strict.
#[must_use]
pub fn parse(bytes: &[u8]) -> Option<Value> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    let value = Strict(0).deserialize(&mut reader).ok()?;
    reader.end().ok()?;
    value.is_object().then_some(value)
}

/// Whether a member may have this name. ASCII only, so that the order of bytes is the order
/// of RFC 8785.
#[must_use]
pub fn is_name(name: &str) -> bool {
    let sign = |b: u8| b.is_ascii_alphanumeric() || b"_.-".contains(&b);
    (1..=64).contains(&name.len()) && name.bytes().all(sign)
}

/// The canonical bytes of a value that [`parse`] has read.
#[must_use]
pub fn canonical(value: &Value) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

fn write(value: &Value, out: &mut String) {
    match value {
        Value::Object(members) => {
            let mut sorted: Vec<_> = members.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            for (place, (name, member)) in sorted.into_iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                out.push_str(&Value::from(name.as_str()).to_string());
                out.push(':');
                write(member, out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (place, item) in items.iter().enumerate() {
                if place > 0 {
                    out.push(',');
                }
                write(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

#[derive(Clone, Copy)]
struct Strict(u8);

impl Strict {
    fn deeper<E: Error>(self) -> Result<Self, E> {
        let depth = self.0.checked_add(1).filter(|d| *d <= MAX_DEPTH);
        depth.map(Self).ok_or_else(|| E::custom("too deep"))
    }
}

impl<'de> DeserializeSeed<'de> for Strict {
    type Value = Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, from: D) -> Result<Value, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Strict {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a strict document")
    }

    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Err(E::custom("null"))
    }

    fn visit_bool<E: Error>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }

    fn visit_i64<E: Error>(self, v: i64) -> Result<Value, E> {
        let kept = (-MAX_NUMBER..=MAX_NUMBER).contains(&v);
        kept.then(|| Value::from(v))
            .ok_or_else(|| E::custom("number"))
    }

    fn visit_u64<E: Error>(self, v: u64) -> Result<Value, E> {
        self.visit_i64(i64::try_from(v).map_err(|_| E::custom("number"))?)
    }

    fn visit_str<E: Error>(self, v: &str) -> Result<Value, E> {
        Ok(Value::from(v))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let inner = self.deeper()?;
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(inner)? {
            if items.len() >= MAX_ENTRIES {
                return Err(A::Error::custom("too long"));
            }
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let inner = self.deeper()?;
        let mut members = Map::new();
        while let Some(name) = map.next_key::<String>()? {
            let member = map.next_value_seed(inner)?;
            let fits = is_name(&name) && members.len() < MAX_ENTRIES;
            if !fits || members.insert(name, member).is_some() {
                return Err(A::Error::custom("member"));
            }
        }
        Ok(Value::Object(members))
    }
}
