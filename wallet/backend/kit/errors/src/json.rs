// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form of the errors contract as JSON.

use kit_ids::MovementId;
use serde_json::{Map, Value as Json, json};

use crate::{Advice, Code, Names, Outward, RecordId, ToRead, Value, codes};

fn written(value: Value) -> Json {
    match value {
        Value::Count(count) => json!(count),
        Value::Amount(money) => json!({
            "currency_code": money.currency().code(),
            "minor_units": money.minor_units().to_string(),
        }),
        Value::Instant(at) => json!(at.to_string()),
        Value::Field(name) => json!(name),
        Value::Names(names) => names.iter().collect(),
    }
}

impl Outward {
    /// The answer as JSON: `retry_after` in whole seconds, an amount as its currency and the
    /// number of smallest units as text, an instant as text in UTC.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let values: Map<String, Json> = self
            .message_args()
            .iter()
            .map(|(name, value)| ((*name).to_owned(), written(*value)))
            .collect();
        let code = self.code();
        let mut fields = Map::new();
        let mut put = |name: &str, value: Json| fields.insert(name.to_owned(), value);
        put("code", json!(code.to_string()));
        put("reason", json!(code.reason()));
        put("message_key", json!(code.message_key()));
        put("message_args", Json::Object(values));
        put("retry", json!(self.advice().name()));
        match self.advice() {
            Advice::No | Advice::NewIntention => {}
            Advice::After(seconds) => {
                put("retry_after", json!(seconds));
            }
            Advice::ReadState(ToRead::Movement(movement)) => {
                put("movement_id", json!(movement.to_string()));
            }
            Advice::ReadState(ToRead::Record(record)) => {
                put("record_id", json!(record.to_string()));
            }
        }
        if let Some(next_step) = self.next_step() {
            put("next_step", json!(next_step));
        }
        put("trace_id", json!(self.trace_id()));
        Json::Object(fields)
    }
}

/// A value in an answer of another part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReceivedValue {
    /// A count.
    Count(u32),
    /// An amount in smallest units. The currency has the right form and may still be unknown.
    Amount {
        /// The three letters of the currency.
        currency_code: String,
        /// The number of smallest units.
        minor_units: i64,
    },
    /// An instant or the name of a field.
    Text(String),
    /// Several names. They have the right form and may still be unknown.
    Names(Vec<String>),
}

/// An answer that another part gave. It is no [`Outward`], so that a program cannot pass on a
/// foreign answer as its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    /// The code, or nothing if this release does not know it.
    pub code: Option<Code>,
    /// The code as it was received, of the form `WLT-NNNN`.
    pub code_text: String,
    /// The stable name in capitals.
    pub reason: String,
    /// The key of the text for the person.
    pub message_key: String,
    /// The values for the text.
    pub message_args: Vec<(String, ReceivedValue)>,
    /// What the caller has to do.
    pub advice: Advice,
    /// The route or action that helps.
    pub next_step: Option<String>,
    /// The identifier for support.
    pub trace_id: String,
}

impl Received {
    /// Reads an answer. Fields that this release does not know are left out. Nothing comes back
    /// if a known field is missing or malformed or if the advice does not fit its field; then
    /// the outcome is unknown.
    #[must_use]
    pub fn read(answer: &Json) -> Option<Self> {
        let fields = answer.as_object()?;
        let text = |name: &str| fields.get(name)?.as_str().map(str::to_owned);
        let code_text = text("code")?;
        let number = number_of(&code_text)?;
        let next_step = match fields.get("next_step") {
            None => None,
            Some(step) => Some(step.as_str()?.to_owned()),
        };
        let message_args = fields.get("message_args")?.as_object()?;
        let message_args = message_args
            .iter()
            .map(|(name, value)| Some((name.clone(), read_value(value)?)))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            code: codes::find(number),
            code_text,
            reason: text("reason")?,
            message_key: text("message_key")?,
            message_args,
            advice: read_advice(fields)?,
            next_step,
            trace_id: text("trace_id")?,
        })
    }
}

fn number_of(code: &str) -> Option<u16> {
    let digits = code.strip_prefix("WLT-")?;
    let formed = digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit());
    formed.then(|| digits.parse().ok()).flatten()
}

fn read_advice(fields: &Map<String, Json>) -> Option<Advice> {
    let after = fields.get("retry_after");
    let movement = fields.get("movement_id");
    let record = fields.get("record_id");
    match (fields.get("retry")?.as_str()?, after, movement, record) {
        ("no", None, None, None) => Some(Advice::No),
        ("new_intention", None, None, None) => Some(Advice::NewIntention),
        ("after", Some(seconds), None, None) => {
            u32::try_from(seconds.as_u64()?).ok().map(Advice::After)
        }
        ("read_state", None, Some(id), None) => {
            let movement = MovementId::parse(id.as_str()?).ok()?;
            Some(Advice::ReadState(movement.into()))
        }
        ("read_state", None, None, Some(id)) => {
            let record = RecordId::parse(id.as_str()?)?;
            Some(Advice::ReadState(record.into()))
        }
        _ => None,
    }
}

/// Whether a text has the form of a name, so that no words of a person pass for one.
fn is_name(text: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.".contains(&b);
    text.len() <= 50
        && text.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && text.bytes().all(allowed)
}

fn read_value(value: &Json) -> Option<ReceivedValue> {
    match value {
        Json::Number(count) => {
            let count = u32::try_from(count.as_u64()?).ok()?;
            Some(ReceivedValue::Count(count))
        }
        Json::String(text) => Some(ReceivedValue::Text(text.clone())),
        Json::Array(names) if u32::try_from(names.len()).is_ok_and(|n| n <= Names::MOST) => {
            let names = names
                .iter()
                .map(|name| name.as_str().filter(|n| is_name(n)));
            let names = names.map(|name| name.map(str::to_owned));
            names.collect::<Option<_>>().map(ReceivedValue::Names)
        }
        Json::Object(fields) if fields.len() == 2 => {
            let currency_code = fields.get("currency_code")?.as_str()?;
            let letters = currency_code.len() == 3;
            if !letters || !currency_code.bytes().all(|b| b.is_ascii_uppercase()) {
                return None;
            }
            let text = fields.get("minor_units")?.as_str()?;
            let minor_units: i64 = text.parse().ok()?;
            // Only the one form that is written: no plus sign and no leading zero.
            (minor_units.to_string() == text).then(|| ReceivedValue::Amount {
                currency_code: currency_code.to_owned(),
                minor_units,
            })
        }
        _ => None,
    }
}
