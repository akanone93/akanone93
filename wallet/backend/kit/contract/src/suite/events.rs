// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of the sample events.

use std::path::Path;

use kit_ids::{CauseId, EventId, Instant};
use serde_json::Value;

use crate::{Code, EventSet, Fields, Misfit, Reading, Token, Wire};

/// Checks the sample of every event of a module: `<folder>/<event>.json` holds an envelope of
/// this type, and its `data` is read by its type and written back unchanged. Returns what was
/// found; an empty list is a pass.
#[must_use]
pub fn events<E: EventSet>(folder: &Path) -> Vec<String> {
    let checked = E::KINDS.iter().filter_map(|kind| {
        let name = kind.split('.').nth(1).unwrap_or_default();
        let text = std::fs::read_to_string(folder.join(format!("{name}.json")));
        let text = text.map_err(|e| e.to_string());
        let fault = text.and_then(|text| sample::<E>(kind, &text)).err()?;
        Some(format!("{kind}: {fault}"))
    });
    checked.collect()
}

fn sample<E: EventSet>(kind: &str, text: &str) -> Result<(), String> {
    let value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let data = envelope(kind, value).map_err(|m| format!("{m:?}"))?;
    let event = E::read(kind, data.clone()).map_err(|m| format!("data: {m:?}"))?;
    match event {
        Some(event) if event.kind() == kind && event.data() == data => Ok(()),
        _ => Err("data: not in the form in which it is written".to_owned()),
    }
}

/// A code, or a word with a number such as `block:7`, as the reader of events takes it.
fn is_subject(text: &str) -> bool {
    let numbered = text.split_once(':').is_some_and(|(word, number)| {
        (1..=20).contains(&word.len())
            && word.bytes().all(|sign| sign.is_ascii_lowercase())
            && (1..=19).contains(&number.len())
            && number.bytes().all(|sign| sign.is_ascii_digit())
    });
    numbered || Code::parse(text).is_ok()
}

fn envelope(name: &str, value: Value) -> Result<Value, Misfit> {
    let wrong = |field| Misfit {
        field,
        rule: crate::Rule::Form,
    };
    let mut fields = Fields::open("Event", value, Reading::REQUEST)?;
    let version: Code = fields.take("specversion")?;
    let _: EventId = fields.take("id")?;
    let kind: Code = fields.take("type")?;
    let _: Code = fields.take("source")?;
    let subject: Anything = fields.take("subject")?;
    if !subject.0.as_str().is_some_and(is_subject) {
        return Err(wrong("subject"));
    }
    let _: Instant = fields.take("time")?;
    let sequence: u64 = fields.take("sequence")?;
    let _: CauseId = fields.take("cause")?;
    let _: Token = fields.take("traceparent")?;
    let data: Anything = fields.take("data")?;
    fields.close()?;
    if version.as_str() != "1.0" {
        return Err(wrong("specversion"));
    }
    if kind.as_str() != name {
        return Err(wrong("type"));
    }
    if sequence == 0 {
        return Err(wrong("sequence"));
    }
    Ok(data.0)
}

/// The `data`, read later by its own type.
struct Anything(Value);

impl Wire for Anything {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        Ok(Self(value))
    }

    fn write(&self) -> Value {
        self.0.clone()
    }
}
