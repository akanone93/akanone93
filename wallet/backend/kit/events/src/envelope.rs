// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The envelope of an event: `CloudEvents` 1.0 in JSON.

use kit_db::{At, RowId, Trace};
use kit_ids::{CauseId, CellId, EventId, Instant};
use serde_json::{Map, Value};

use crate::publish::schema_of;

/// The longest envelope that is read: the data and room for the other fields.
const LONGEST: usize = 131_072;
const FIELDS: [&str; 10] = [
    "specversion",
    "id",
    "type",
    "source",
    "subject",
    "time",
    "sequence",
    "cause",
    "traceparent",
    "data",
];

/// A text that is no envelope of an event. Names the field, never its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not an envelope of an event: {field}")]
pub struct NotAnEnvelope {
    /// The field that is missing, unknown or malformed.
    pub field: &'static str,
}

/// An event on its way. What it says is news; it is not yet known whether the sender may say it.
#[derive(Clone, PartialEq, Eq)]
pub struct Envelope {
    pub(crate) id: EventId,
    pub(crate) kind: String,
    pub(crate) cell: CellId,
    pub(crate) source: String,
    pub(crate) subject: String,
    pub(crate) time: Instant,
    pub(crate) sequence: i64,
    pub(crate) cause: CauseId,
    pub(crate) trace: Trace,
    pub(crate) data: Value,
}

impl std::fmt::Debug for Envelope {
    /// Leaves out the data.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Envelope")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("subject", &self.subject)
            .field("sequence", &self.sequence)
            .finish_non_exhaustive()
    }
}

impl Envelope {
    /// The ID of the event.
    #[must_use]
    pub const fn id(&self) -> EventId {
        self.id
    }

    /// The type with its major version.
    #[must_use]
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// The module that says it has sent the event, by its name in the module map.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The schema with whose name the type begins.
    pub(crate) fn schema(&self) -> &str {
        schema_of(&self.kind)
    }

    /// The ID of the entity that the event is about.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// The number within the subject.
    #[must_use]
    pub const fn sequence(&self) -> i64 {
        self.sequence
    }

    /// When the change was made.
    #[must_use]
    pub const fn time(&self) -> Instant {
        self.time
    }

    /// The trace of the request that led to the change.
    #[must_use]
    pub const fn trace(&self) -> Trace {
        self.trace
    }

    /// What it says: IDs, codes, amounts and states.
    #[must_use]
    pub const fn data(&self) -> &Value {
        &self.data
    }

    /// The envelope as JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let texts = [
            ("specversion", "1.0".to_owned()),
            ("id", self.id.to_string()),
            ("type", self.kind.clone()),
            ("source", format!("{}/{}", self.cell, self.source)),
            ("subject", self.subject.clone()),
            ("time", self.time.to_string()),
            ("sequence", self.sequence.to_string()),
            ("cause", self.cause.to_string()),
            ("traceparent", self.trace_parent()),
        ];
        let mut fields: Map<String, Value> = texts
            .into_iter()
            .map(|(name, text)| (name.to_owned(), Value::String(text)))
            .collect();
        fields.insert("data".to_owned(), self.data.clone());
        Value::Object(fields).to_string()
    }

    /// Reads an envelope. Refuses a missing, unknown or malformed field and a text that is
    /// longer than any event.
    ///
    /// # Errors
    /// `NotAnEnvelope` with the name of the field.
    pub fn read(json: &[u8]) -> Result<Self, NotAnEnvelope> {
        let wrong = |field| move || NotAnEnvelope { field };
        if json.len() > LONGEST {
            return Err(wrong("size")());
        }
        let Ok(Value::Object(mut fields)) = serde_json::from_slice(json) else {
            return Err(wrong("json")());
        };
        if fields.keys().any(|name| !FIELDS.contains(&name.as_str())) {
            return Err(wrong("unknown")());
        }
        let data = fields.remove("data").filter(Value::is_object);
        let text = |field: &'static str| {
            let value = fields.get(field).and_then(Value::as_str);
            value.ok_or(NotAnEnvelope { field })
        };
        if text("specversion")? != "1.0" {
            return Err(wrong("specversion")());
        }
        let kind = text("type")?;
        let (cell, module) = text("source")?
            .split_once('/')
            .ok_or_else(wrong("source"))?;
        if !is_name(module) {
            return Err(wrong("source")());
        }
        if !is_kind(kind) {
            return Err(wrong("type")());
        }
        Ok(Self {
            id: EventId::parse(text("id")?).map_err(|_| wrong("id")())?,
            kind: kind.to_owned(),
            cell: CellId::parse(cell).map_err(|_| wrong("source")())?,
            source: module.to_owned(),
            subject: subject(text("subject")?).ok_or_else(wrong("subject"))?,
            time: Instant::parse(text("time")?).map_err(|_| wrong("time")())?,
            sequence: number(text("sequence")?).ok_or_else(wrong("sequence"))?,
            cause: CauseId::parse(text("cause")?).map_err(|_| wrong("cause")())?,
            trace: trace(text("traceparent")?).ok_or_else(wrong("traceparent"))?,
            data: data.ok_or_else(wrong("data"))?,
        })
    }

    /// The trace of the request, with the last 8 bytes of the event ID as the span.
    fn trace_parent(&self) -> String {
        let id = self.id.to_bytes();
        let (_, span) = id.split_at(8);
        let span = span
            .iter()
            .fold(0_u64, |bits, byte| (bits << 8) | u64::from(*byte));
        let trace = u128::from_be_bytes(*self.trace.as_bytes());
        format!("00-{trace:032x}-{span:016x}-01")
    }
}

/// The name of a module or schema.
fn is_name(text: &str) -> bool {
    let known = |sign: u8| sign.is_ascii_lowercase() || sign == b'-';
    (1..=40).contains(&text.len()) && text.bytes().all(known) && !text.starts_with('-')
}

/// Schema, name of the event and major version, such as `ledger.dayClosed.v1`.
fn is_kind(text: &str) -> bool {
    let mut parts = text.split('.');
    let (Some(schema), Some(event), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let number = version.strip_prefix('v').and_then(number);
    is_name(schema)
        && (1..=60).contains(&event.len())
        && event.starts_with(|sign: char| sign.is_ascii_lowercase())
        && event.bytes().all(|sign| sign.is_ascii_alphanumeric())
        && number.is_some_and(|number| number < 1000)
}

/// An entity ID, a UUID, a business day also of one currency, or a word with a number such as
/// `block:7`. Never a name or a number of a person.
fn subject(text: &str) -> Option<String> {
    let digits = |text: &str| text.bytes().all(|sign| sign.is_ascii_digit());
    let lower = |text: &str| text.bytes().all(|sign| sign.is_ascii_lowercase());
    let hex = |text: &str| {
        text.bytes()
            .all(|sign| matches!(sign, b'0'..=b'9' | b'a'..=b'f'))
    };
    let groups = |text: &str, lengths: &[usize]| {
        let found = text.split('-').map(str::len);
        found.eq(lengths.iter().copied())
    };
    let is_day = |text: &str| groups(text, &[4, 2, 2]) && digits(&text.replace('-', ""));
    let is_entity = text.split_once('_').is_some_and(|(prefix, body)| {
        let known = |sign: u8| sign.is_ascii_lowercase() || sign.is_ascii_digit();
        prefix.len() == 3 && lower(prefix) && body.len() == 26 && body.bytes().all(known)
    });
    let is_uuid = groups(text, &[8, 4, 4, 4, 12]) && hex(&text.replace('-', ""));
    let is_numbered = text.split_once(':').is_some_and(|(word, rest)| {
        let currency = word.len() == 3 && word.bytes().all(|sign| sign.is_ascii_uppercase());
        let counted = (1..=20).contains(&word.len())
            && lower(word)
            && (1..=19).contains(&rest.len())
            && digits(rest);
        counted || (currency && is_day(rest))
    });
    (is_entity || is_uuid || is_day(text) || is_numbered).then(|| text.to_owned())
}

fn number(text: &str) -> Option<i64> {
    let digits = text.bytes().all(|sign| sign.is_ascii_digit()) && !text.starts_with('0');
    digits.then(|| text.parse().ok()).flatten()
}

fn trace(text: &str) -> Option<Trace> {
    let mut parts = text.split('-');
    let (version, trace, span) = (parts.next()?, parts.next()?, parts.next()?);
    let flags = parts.next()?;
    let hex = |part: &str, length: usize| {
        part.len() == length
            && part
                .bytes()
                .all(|sign| matches!(sign, b'0'..=b'9' | b'a'..=b'f'))
    };
    let fits = version == "00" && hex(trace, 32) && hex(span, 16) && hex(flags, 2);
    if !fits || parts.next().is_some() {
        return None;
    }
    let bits = u128::from_str_radix(trace, 16).ok()?;
    (bits != 0).then(|| Trace::new(bits.to_be_bytes()))
}

/// A row of the outbox.
pub(crate) type EventRow = (RowId, String, i64, At, Trace, RowId, String, kit_db::Digest);

/// Makes the envelope of a row; `None` if the row holds what this program cannot have written.
pub(crate) fn of_row(
    cell: CellId,
    source: &str,
    subject: &str,
    row: &EventRow,
) -> Option<Envelope> {
    let (id, kind, sequence, at, trace, cause, data, _) = row;
    Some(Envelope {
        id: EventId::from_bytes(*id.as_bytes()).ok()?,
        kind: kind.clone(),
        cell,
        source: source.to_owned(),
        subject: subject.to_owned(),
        time: at.0,
        sequence: *sequence,
        cause: CauseId::from_bytes(*cause.as_bytes()).ok()?,
        trace: *trace,
        data: serde_json::from_str(data).ok()?,
    })
}
