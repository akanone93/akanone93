// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The finished message as places and values, the same for every form (GRD-071).

use std::collections::BTreeMap;

use crate::json::{self, Json};
use crate::xml;

/// What stands at one place.
#[derive(PartialEq, Eq)]
pub(crate) enum Value {
    /// A text as it stands there.
    Text(String),
    /// A number as it was written.
    Number(String),
    /// What no money place may hold: a word, or a text written with an escape.
    Other,
}

/// The places of one payment.
pub(crate) type Record = BTreeMap<String, Value>;

/// One field of a message with fixed fields.
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) width: usize,
}

/// The form of a message.
pub(crate) enum Format {
    /// JSON; places are JSON pointers.
    Json,
    /// XML; places are paths of elements, `@name` for an attribute.
    Xml,
    /// Fields of fixed width one after another; places are their names.
    Fixed(Vec<Field>),
    /// Lines with this many columns, one payment a line; places are column numbers from 0.
    Columns(usize),
}

impl Format {
    /// One record for each payment. Nothing where the message is not exactly of this form.
    pub(crate) fn read(&self, body: &[u8]) -> Option<Vec<Record>> {
        match self {
            Self::Json => {
                let mut found = BTreeMap::new();
                flatten(json::read(body)?, String::new(), &mut found)?;
                Some(vec![found])
            }
            Self::Xml => xml::read(body).map(|found| vec![found]),
            Self::Fixed(fields) => fixed(fields, body).map(|found| vec![found]),
            Self::Columns(count) => columns(*count, body),
        }
    }
}

fn flatten(value: Json, place: String, into: &mut Record) -> Option<()> {
    let leaf = match value {
        Json::Object(members) => {
            // An empty structure is at no registered place.
            (!members.is_empty()).then_some(())?;
            for (name, value) in members {
                if name.is_empty() || name.contains(['/', '~']) {
                    return None;
                }
                flatten(value, format!("{place}/{name}"), into)?;
            }
            return Some(());
        }
        Json::Array(items) => {
            (!items.is_empty()).then_some(())?;
            for (n, value) in items.into_iter().enumerate() {
                flatten(value, format!("{place}/{n}"), into)?;
            }
            return Some(());
        }
        Json::Text {
            value,
            escaped: false,
        } => Value::Text(value),
        Json::Number(number) => Value::Number(number),
        Json::Text { .. } | Json::Word => Value::Other,
    };
    into.insert(place, leaf).is_none().then_some(())
}

/// Printable ASCII of exactly the whole width; spaces at the end of a field are filling.
fn fixed(fields: &[Field], body: &[u8]) -> Option<Record> {
    let mut rest = core::str::from_utf8(body).ok()?;
    if !rest.bytes().all(|b| b == b' ' || b.is_ascii_graphic()) {
        return None;
    }
    let mut found = BTreeMap::new();
    for field in fields {
        let (value, after) = rest.split_at_checked(field.width)?;
        let value = Value::Text(value.trim_end_matches(' ').to_owned());
        found.insert(field.name.clone(), value);
        rest = after;
    }
    rest.is_empty().then_some(found)
}

/// Every line ends with a line feed. Quoting could hide a separator: refused.
fn columns(count: usize, body: &[u8]) -> Option<Vec<Record>> {
    let text = core::str::from_utf8(body).ok()?.strip_suffix('\n')?;
    text.split('\n')
        .map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            let odd = line.chars().any(|one| one == '"' || one.is_control());
            (!odd && cells.len() == count).then(|| {
                let cells = cells.into_iter().enumerate();
                cells
                    .map(|(n, cell)| (n.to_string(), Value::Text(cell.to_owned())))
                    .collect()
            })
        })
        .collect()
}
