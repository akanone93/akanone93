// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A record of a part as proofs §11.2 has it, read strictly: every member is known and has its
//! one form, so that no name, number of a person, text or line break can stand in one.

use proofs::{Object, Value, Word as _};
use wallet_verify::{ENTRY_LIMIT, Fault};

use crate::signal::severity;

const KINDS: [&str; 13] = [
    "start", "stop", "call", "denied", "read", "change", "key", "permit", "outside", "staff",
    "config", "signal", "decoy",
];

/// The most IDs that a record names; above that it names their number.
const MOST_SUBJECTS: usize = 20;

/// The members of one record.
pub(crate) struct Record {
    pub(crate) kind: String,
    pub(crate) op: String,
    pub(crate) peer: String,
    pub(crate) build: String,
    pub(crate) at: i64,
    pub(crate) instance: String,
    pub(crate) module: String,
    pub(crate) trace: String,
    pub(crate) cause: Option<String>,
    pub(crate) principal: Option<String>,
    pub(crate) subjects: Vec<String>,
    pub(crate) number: Option<i64>,
    pub(crate) purpose: Option<String>,
    pub(crate) result: Option<String>,
    pub(crate) size: Option<i64>,
    pub(crate) source: Option<String>,
}

fn all(text: &str, most: usize, allowed: impl Fn(u8) -> bool) -> bool {
    !text.is_empty() && text.len() <= most && text.bytes().all(allowed)
}

/// Lower-case hexadecimal digits of exactly this length.
fn hex(text: &str, length: usize) -> bool {
    text.len() == length && all(text, length, |b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A letter of the name of an operation, job or purpose.
fn name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'_'
}

/// The word of a program or module.
fn word(text: &str) -> bool {
    all(text, 60, |b| b.is_ascii_lowercase() || b"_-.".contains(&b))
}

/// An ID: a short prefix and 26 letters of base 32. No name or number has this form.
pub(crate) fn id(text: &str) -> bool {
    let letter = |b: u8| b.is_ascii_digit() || (b.is_ascii_lowercase() && !b"ilou".contains(&b));
    text.split_once('_').is_some_and(|(prefix, rest)| {
        all(prefix, 5, |b| b.is_ascii_lowercase()) && rest.len() == 26 && all(rest, 26, letter)
    })
}

/// A code of an error, `WLT-0001`.
fn code(text: &str) -> bool {
    text.split_once('-').is_some_and(|(prefix, number)| {
        all(prefix, 4, |b| b.is_ascii_uppercase())
            && number.len() == 4
            && all(number, 4, |b| b.is_ascii_digit())
    })
}

/// The chain `<instance>.<module>`.
fn chain(text: &str) -> Option<(&str, &str)> {
    let (instance, module) = text.split_once('.')?;
    (hex(instance, 32) && word(module) && !module.contains('.')).then_some((instance, module))
}

fn optional(
    from: &mut Object,
    name: &str,
    sound: impl Fn(&str) -> bool,
) -> Result<Option<String>, Fault> {
    match from.take(name) {
        None => Ok(None),
        Some(Value::Text(value)) if sound(&value) => Ok(Some(value)),
        Some(_) => Err(Fault::Form),
    }
}

fn must(from: &mut Object, name: &str, sound: impl Fn(&str) -> bool) -> Result<String, Fault> {
    optional(from, name, sound)?.ok_or(Fault::Form)
}

fn whole(text: &str) -> Result<i64, Fault> {
    let number = u64::read(text).map_err(|_| Fault::Form)?;
    i64::try_from(number).map_err(|_| Fault::Form)
}

fn subjects(from: &mut Object) -> Result<Vec<String>, Fault> {
    match from.take("subjects") {
        None => Ok(Vec::new()),
        Some(Value::List(all))
            if !all.is_empty() && all.len() <= MOST_SUBJECTS && all.iter().all(|s| id(s)) =>
        {
            Ok(all)
        }
        Some(_) => Err(Fault::Form),
    }
}

impl Record {
    /// Reads the body of a record that `part` sends on the chain `sent_on`.
    pub(crate) fn read(body: &str, part: &str, sent_on: &str) -> Result<Self, Fault> {
        let mut from = Object::read(body.as_bytes(), ENTRY_LIMIT).map_err(|_| Fault::Form)?;
        // A part tells only for itself, and only on the chain that it names.
        must(&mut from, "part", |p| p == part && word(p))?;
        let named = must(&mut from, "instance", |i| i == sent_on)?;
        let (instance, module) = chain(&named).ok_or(Fault::Form)?;
        let kind = must(&mut from, "kind", |k| KINDS.contains(&k))?;
        let signal = kind == "signal";
        let op = must(&mut from, "op", |op| {
            if signal {
                severity(op).is_some()
            } else {
                // A use of a key names the key, which has no dot.
                all(op, 100, name) && op.contains('.')
                    || (kind == "key" && all(op, 100, word_or_digit))
            }
        })?;
        let record = Self {
            peer: must(&mut from, "peer", word_digit)?,
            build: must(&mut from, "build", |b| hex(b, 64))?,
            at: whole(&must(&mut from, "at", |_| true)?)?,
            trace: must(&mut from, "trace", |t| hex(t, 32))?,
            cause: optional(&mut from, "cause", |c| hex(c, 32))?,
            principal: optional(&mut from, "principal", id)?,
            subjects: subjects(&mut from)?,
            number: optional(&mut from, "number", |_| true)?
                .map(|n| whole(&n))
                .transpose()?,
            // A registered purpose is an operation or job: it always has a dot.
            purpose: optional(&mut from, "purpose", |p| {
                all(p, 80, name) && p.contains('.')
            })?,
            result: optional(&mut from, "result", code)?,
            size: optional(&mut from, "size", |_| true)?
                .map(|n| whole(&n))
                .transpose()?,
            source: optional(&mut from, "source", |s| hex(s, 64))?,
            instance: instance.to_owned(),
            module: module.to_owned(),
            kind,
            op,
        };
        from.finish().map_err(|_| Fault::Form)?;
        let many = record.number.is_some_and(|n| {
            usize::try_from(n).is_ok_and(|n| n > MOST_SUBJECTS) && record.subjects.is_empty()
        });
        // A record of configuration without subjects says the snapshot that the part uses (CFG-049).
        let snapshot = record.kind == "config" && record.subjects.is_empty();
        let numbered = record.number.is_none() || many || snapshot;
        if record.cause.is_some() != (record.kind == "change") || !numbered {
            return Err(Fault::Form);
        }
        Ok(record)
    }
}

fn word_or_digit(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_-.".contains(&byte)
}

/// The other side of a call: a word, which may carry a number (`rel-9`, a connector).
fn word_digit(text: &str) -> bool {
    all(text, 60, word_or_digit)
}
