// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a release would change (CFG-032), and the parts of an effective value.

use std::collections::BTreeSet;

use kit_contract::{Code, PersonalText};
use kit_ids::CalendarDate;
use serde_json::Value;

use crate::checks::Documents;
use crate::module::{Stop, code};
use crate::values::{Rule, Setting};
use crate::{
    ConfigBound, ConfigChangedKey, ConfigDirection, ConfigLevel, ConfigSource, base64, json,
};

pub(crate) struct Preview {
    pub(crate) changes: Vec<ConfigChangedKey>,
    pub(crate) products: Vec<Code>,
    pub(crate) texts: Vec<Code>,
}

/// The changed settings and members, the products and the changed texts of the drafts.
pub(crate) fn of(
    before: &Documents,
    after: &Documents,
    drafts: &[(String, String)],
) -> Result<Preview, Stop> {
    let mut preview = Preview {
        changes: Vec::new(),
        products: Vec::new(),
        texts: Vec::new(),
    };
    for draft in drafts {
        let (kind, name) = draft;
        if kind == "products" {
            preview.products.push(code(name)?);
        }
        let (old, new) = (members(before.get(draft)), members(after.get(draft)));
        let names: BTreeSet<&String> = old.iter().chain(&new).map(|(n, _)| n).collect();
        for member in names {
            let (was, is) = (named(&old, member), named(&new, member));
            if was == is {
                continue;
            }
            let text = |v: &Value| base64::encode(json::canonical(v).as_bytes());
            let key = code(&format!("{kind}.{name}.{member}"))?;
            if member.starts_with("names") || member.starts_with("holidays") {
                preview.texts.push(key.clone());
            }
            preview.changes.push(ConfigChangedKey {
                key,
                old_value: was.map(text).transpose()?,
                new_value: is.map(text).transpose()?,
            });
        }
    }
    Ok(preview)
}

fn named<'a>(all: &[(String, &'a Value)], member: &str) -> Option<&'a Value> {
    all.iter().find(|(n, _)| n == member).map(|(_, v)| *v)
}

/// The members of a document; each setting stands for itself.
fn members(document: Option<&Value>) -> Vec<(String, &Value)> {
    let mut found = Vec::new();
    for (name, value) in document.and_then(Value::as_object).into_iter().flatten() {
        match value.as_object().filter(|_| name == "values") {
            Some(values) => found.extend(values.iter().map(|(k, v)| (format!("values.{k}"), v))),
            None => found.push((name.clone(), value)),
        }
    }
    found
}

pub(crate) fn bound(level: ConfigLevel, value: &Setting, rule: Rule) -> Result<ConfigBound, Stop> {
    let direction = match rule {
        Rule::Max => ConfigDirection::Maximum,
        Rule::Min => ConfigDirection::Minimum,
        Rule::Fixed => ConfigDirection::Exact,
        Rule::MayAdd | Rule::Free => ConfigDirection::List,
    };
    let value = base64::encode(value.json().to_string().as_bytes())?;
    Ok(ConfigBound {
        level,
        value,
        direction,
    })
}

/// The source of a country value; nothing where a part of it cannot be read.
pub(crate) fn source(
    holder: &str,
    (title, section, read): &(String, String, String),
) -> Option<ConfigSource> {
    Some(ConfigSource {
        source_document: PersonalText::new(format!("[{holder}] {title}")),
        section: Code::parse(section).ok()?,
        address: None,
        date_read: CalendarDate::parse(read).ok()?,
    })
}
