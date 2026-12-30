// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the error tables have no column for: the values of a code, the cells that describe a
//! text, and the codes of an unknown outcome. Each list names code and reason of every line, so
//! that a line whose code was changed in the documents is refused.

use std::collections::BTreeSet;

use crate::source::{Module, Row};

/// A value that a code carries for its text.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Listed {
    pub(crate) name: String,
    pub(crate) kind: Kind,
}

/// The type of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Count,
    Amount,
    Instant,
    Field,
    Names,
}

impl Kind {
    fn read(name: &str) -> Option<Self> {
        match name {
            "count" => Some(Self::Count),
            "amount" => Some(Self::Amount),
            "instant" => Some(Self::Instant),
            "field" => Some(Self::Field),
            "names" => Some(Self::Names),
            _ => None,
        }
    }
}

/// The names of the lists below `backend/kit/errors/register`.
pub(crate) const VALUES: &str = "values.txt";
pub(crate) const DESCRIPTIONS: &str = "descriptions.txt";
pub(crate) const UNKNOWN: &str = "unknown.txt";

/// As many as `Registered` of the library holds.
pub(crate) const MAX_VALUES: usize = 3;

fn listed(word: &str) -> Result<Listed, &'static str> {
    let (name, kind) = word.split_once(':').ok_or("a value is `name:type`")?;
    let first = name.bytes().next().is_some_and(|b| b.is_ascii_lowercase());
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    if !first || !name.bytes().all(allowed) {
        return Err("the name of a value is not in small letters");
    }
    let kind = Kind::read(kind).ok_or("the type is not count, amount, instant, field or names")?;
    let name = name.to_owned();
    Ok(Listed { name, kind })
}

fn set_values(row: &mut Row, words: &[&str]) -> Result<(), &'static str> {
    if row.alarm || row.unknown {
        return Err("this code must not carry a value");
    }
    if words.is_empty() || words.len() > MAX_VALUES {
        return Err("a line needs one to three values");
    }
    let values: Vec<Listed> = words.iter().map(|w| listed(w)).collect::<Result<_, _>>()?;
    let names: BTreeSet<&str> = values.iter().map(|v| v.name.as_str()).collect();
    if names.len() != values.len() {
        return Err("a name is used twice");
    }
    row.values = values;
    Ok(())
}

fn set(row: &mut Row, list: &str, words: &[&str]) -> Result<(), &'static str> {
    if list == VALUES {
        return set_values(row, words);
    }
    if !words.is_empty() {
        return Err("nothing may follow the reason");
    }
    if list == DESCRIPTIONS {
        if row.customer.is_none() {
            return Err("the customer sees no text for this code");
        }
        row.described = true;
    } else {
        row.unknown = true;
    }
    Ok(())
}

/// Applies one list to the register.
pub(crate) fn apply(register: &mut [Module], list: &str, text: &str) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for (line, content) in (1_usize..).zip(text.lines()) {
        let words: Vec<&str> = content.split_whitespace().collect();
        let (code, reason, rest) = match words.as_slice() {
            [] => continue,
            [first, ..] if first.starts_with('#') => continue,
            [code, reason, rest @ ..] => (*code, *reason, rest),
            [_] => return Err(format!("{list}:{line}: a line needs code and reason")),
        };
        let at = |fault: &str| format!("{list}:{line}: {code}: {fault}");
        if !seen.insert(code) {
            return Err(at("a second line for this code"));
        }
        let row = register
            .iter_mut()
            .flat_map(|module| &mut module.errors)
            .find(|row| row.code == code && row.reason == reason)
            .ok_or_else(|| at("no such code with this reason"))?;
        set(row, list, rest).map_err(at)?;
    }
    Ok(())
}

/// Refuses a cell that plainly describes its text and is not on the list, since clients would
/// show it to a person as it stands.
pub(crate) fn check_descriptions(register: &[Module]) -> Result<(), String> {
    let mut rows = register.iter().flat_map(|module| &module.errors);
    let describes = |row: &Row| row.customer.as_ref().is_some_and(|c| c.contains(", with "));
    match rows.find(|row| describes(row) && !row.described) {
        None => Ok(()),
        Some(row) => Err(format!(
            "{}: the cell describes its text; add the code to {DESCRIPTIONS}",
            row.code
        )),
    }
}

#[cfg(test)]
#[path = "lists_tests.rs"]
mod tests;
