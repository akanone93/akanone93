// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading of foreign data within the limits of §8.4. A repeated name is refused.

use serde_json::{Map, Value};

/// The longest answer that is read.
pub const ANSWER_BYTES: usize = 4 << 20;
/// The deepest nesting that is read.
pub const DEPTH: usize = 32;
/// The most values in one message.
pub const ELEMENTS: usize = 100_000;
/// The most values in one list.
pub const LIST: usize = 1_000;
/// The longest text.
pub const TEXT_BYTES: usize = 64 << 10;

/// Counts values and members and stops at the first limit.
fn walk(value: &Value, depth: usize, values: &mut usize, members: &mut usize) -> Option<()> {
    *values = values.checked_add(1).filter(|n| *n <= ELEMENTS)?;
    match value {
        Value::Object(fields) => {
            let depth = depth.checked_sub(1)?;
            *members = members.checked_add(fields.len())?;
            fields.iter().try_for_each(|(name, field)| {
                (name.len() <= TEXT_BYTES).then_some(())?;
                walk(field, depth, values, members)
            })
        }
        Value::Array(items) => {
            let depth = depth.checked_sub(1)?;
            (items.len() <= LIST).then_some(())?;
            items
                .iter()
                .try_for_each(|item| walk(item, depth, values, members))
        }
        Value::String(text) => (text.len() <= TEXT_BYTES).then_some(()),
        _ => Some(()),
    }
}

/// How many members the text writes: the colons outside of texts.
fn written_members(bytes: &[u8]) -> usize {
    let (mut inside, mut escaped, mut members) = (false, false, 0_usize);
    for byte in bytes {
        match (inside, escaped, byte) {
            (true, true, _) => escaped = false,
            (true, false, b'\\') => escaped = true,
            (_, false, b'"') => inside = !inside,
            (false, _, b':') => members = members.saturating_add(1),
            _ => {}
        }
    }
    members
}

/// An object within the limits, or nothing. Size is checked before anything is read.
#[must_use]
pub fn strict(bytes: &[u8], longest: usize) -> Option<Map<String, Value>> {
    if bytes.len() > longest {
        return None;
    }
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let (mut values, mut members) = (0, 0);
    walk(&value, DEPTH, &mut values, &mut members)?;
    // A parser keeps one of two equal names, so a repeated name leaves fewer members.
    if written_members(bytes) != members {
        return None;
    }
    match value {
        Value::Object(fields) => Some(fields),
        _ => None,
    }
}
