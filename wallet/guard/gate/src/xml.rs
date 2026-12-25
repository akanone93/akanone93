// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small part of XML: elements, attributes and text. No document type, no entity, no comment,
//! no instruction, no section of raw text, and no element twice beside each other.

use std::collections::BTreeMap;

use crate::reading::{Record, Value};

const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
const DEEPEST: usize = 16;
const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// The places of one document and what stands there.
pub(crate) fn read(bytes: &[u8]) -> Option<Record> {
    let text = core::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix(DECLARATION).unwrap_or(text);
    let mut found = BTreeMap::new();
    let rest = element(text.trim_start_matches(SPACE), "", &mut found, 0)?.1;
    rest.trim_start_matches(SPACE).is_empty().then_some(found)
}

fn name(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|one: char| !(one.is_ascii_alphanumeric() || "_.-:".contains(one)))
        .unwrap_or(text.len());
    let (name, rest) = text.split_at_checked(end)?;
    let first = name.chars().next()?;
    (first.is_ascii_alphabetic() || first == '_').then_some((name, rest))
}

fn plain(text: &str) -> bool {
    !text
        .chars()
        .any(|one| "<>&\"".contains(one) || (one.is_control() && !SPACE.contains(&one)))
}

fn put(found: &mut Record, place: String, value: &str) -> Option<()> {
    let value = Value::Text(value.to_owned());
    found.insert(place, value).is_none().then_some(())
}

/// One element at the start of the text: its name in lower case and what follows it.
fn element<'a>(
    text: &'a str,
    above: &str,
    found: &mut Record,
    depth: usize,
) -> Option<(String, &'a str)> {
    let (tag, mut rest) = name(text.strip_prefix('<')?)?;
    // A prefix could name the same element in two ways.
    if depth > DEEPEST || tag.contains(':') {
        return None;
    }
    let place = format!("{above}/{tag}");
    loop {
        let spaced = rest.trim_start_matches(SPACE);
        if let Some(inside) = spaced.strip_prefix('>') {
            rest = inside;
            break;
        }
        if spaced.len() == rest.len() {
            return None;
        }
        let (attribute, after) = name(spaced)?;
        let namespace = attribute.starts_with("xmlns:") || attribute.starts_with("xsi:");
        let (value, after) = after.strip_prefix("=\"")?.split_once('"')?;
        if (attribute.contains(':') && !namespace) || !plain(value) {
            return None;
        }
        put(found, format!("{place}/@{attribute}"), value)?;
        rest = after;
    }
    let closing = format!("</{tag}>");
    let (inside, after) = rest.split_at_checked(rest.find('<')?)?;
    if let Some(after) = after.strip_prefix(&closing) {
        if !plain(inside) {
            return None;
        }
        put(found, place, inside)?;
        return Some((tag.to_ascii_lowercase(), after));
    }
    let mut seen = Vec::new();
    loop {
        let next = rest.trim_start_matches(SPACE);
        if let Some(after) = next.strip_prefix(&closing) {
            return (!seen.is_empty()).then(|| (tag.to_ascii_lowercase(), after));
        }
        let (child, after) = element(next, &place, found, depth.checked_add(1)?)?;
        if seen.contains(&child) {
            return None;
        }
        seen.push(child);
        rest = after;
    }
}
