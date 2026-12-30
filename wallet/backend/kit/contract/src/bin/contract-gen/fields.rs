// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Messages and codes of a `.proto` file. A form that has no plain type is refused, so that
//! nothing reaches a module unread.

use std::collections::BTreeSet;

use kit_contract::{ENTITY_IDS, Value};

/// Words after `Type:` for texts that are no entity ID, with their Rust types.
const TEXTS: [(&str, &str); 20] = [
    ("entity", "kit_contract::EntityRef"),
    ("code", "kit_contract::Code"),
    ("uuid", "kit_contract::UuidText"),
    ("hash", "kit_contract::Hash"),
    ("token", "kit_contract::Token"),
    ("session token", "kit_contract::SessionToken"),
    ("decimal", "kit_contract::Decimal"),
    ("duration", "kit_contract::Duration"),
    ("country", "kit_contract::Country"),
    ("language", "kit_contract::Language"),
    ("base64", "kit_contract::Base64"),
    ("web address", "kit_contract::WebAddress"),
    ("personal", "kit_contract::PersonalText"),
    ("personal text", "kit_contract::PersonalNote"),
    ("masked", "kit_contract::Masked"),
    ("currency", "kit_money::Currency"),
    ("instant", "kit_ids::Instant"),
    ("business date", "kit_ids::BusinessDate"),
    ("calendar date", "kit_ids::CalendarDate"),
    ("movement reference", "kit_ids::MovementReference"),
];

/// The part of a file, which a request holds at most once.
pub(crate) const FILE_PART: &str = "kit_contract::FilePart";

/// The confirmation of a person, as a module hands it on.
pub(crate) const CONFIRMATION: &str = "kit_contract::Confirmation";

/// The types that hold data of a person.
const PERSONAL: [&str; 4] = [
    "kit_contract::PersonalText",
    "kit_contract::PersonalNote",
    CONFIRMATION,
    FILE_PART,
];

/// Messages of `types.proto` that have a plain type.
const SHARED: [(&str, &str); 7] = [
    (".wallet.v1.Money", "kit_money::Money"),
    (".wallet.v1.Ppm", "kit_money::Ppm"),
    (".wallet.v1.Rate", "kit_money::Rate"),
    (".wallet.v1.FilePart", FILE_PART),
    (".wallet.v1.FileHead", "kit_contract::FileHead"),
    (".wallet.v1.Confirmation", CONFIRMATION),
    (
        ".wallet.v1.ConfirmationMethod",
        "kit_contract::ConfirmationMethod",
    ),
];

#[derive(Debug)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) kind: String,
    /// The most entries of a list, where its comment says another number than the usual one.
    pub(crate) most: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Codes {
    pub(crate) name: String,
    pub(crate) about: String,
    /// Name in a message, name in the documents, meaning.
    pub(crate) values: Vec<(String, String, String)>,
}

#[derive(Debug)]
pub(crate) struct Message {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) fields: Vec<Field>,
    /// Whether exactly one field is given.
    pub(crate) choice: bool,
}

pub(crate) fn text<'a>(value: &'a Value, member: &str) -> &'a str {
    value
        .get(member)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

pub(crate) fn list<'a>(value: &'a Value, member: &str) -> &'a [Value] {
    let items = value.get(member).and_then(Value::as_array);
    items.map_or(&[], Vec::as_slice)
}

/// One `.proto` file with the name of its service, which its messages carry in front.
pub(crate) struct Source<'a> {
    pub(crate) file: &'a Value,
    pub(crate) name: &'a str,
    pub(crate) service: &'a str,
}

impl Source<'_> {
    /// The comment above the thing at a path; refused if there is none.
    pub(crate) fn about(&self, path: &[usize]) -> Result<String, String> {
        let info = self.file.get("sourceCodeInfo").unwrap_or(&Value::Null);
        let path: Vec<Value> = path.iter().map(|step| Value::from(*step)).collect();
        let place = list(info, "location")
            .iter()
            .find(|location| list(location, "path") == path.as_slice());
        let comment = place.map_or("", |location| text(location, "leadingComments"));
        let words: Vec<&str> = comment.split_whitespace().collect();
        if words.is_empty() {
            return Err(format!("{}: a comment is missing at {path:?}", self.name));
        }
        Ok(words.join(" "))
    }

    pub(crate) fn fault(&self, message: &str, field: &str, fault: &str) -> String {
        format!("{}: {message}.{field}: {fault}", self.name)
    }

    /// The name of a type of this package in Rust.
    fn local(&self, name: &str) -> String {
        let name = name.trim_start_matches(".wallet.v1.");
        name.strip_prefix(self.service).unwrap_or(name).to_owned()
    }
}

/// Splits the comment of a field into its text and the word after `Type:`.
fn typed(comment: &str) -> (String, Option<String>) {
    match comment.rsplit_once("Type: ") {
        Some((about, word)) => {
            let word = word.trim_end_matches('.').to_owned();
            (about.trim().to_owned(), Some(word))
        }
        None => (comment.to_owned(), None),
    }
}

/// The largest number of entries that a comment names, as in `At most 2000.`
fn most(comment: &str) -> Result<Option<usize>, String> {
    let Some((_, rest)) = comment.split_once("At most ") else {
        return Ok(None);
    };
    let number = rest.split([' ', '.']).next().unwrap_or_default();
    match number.parse() {
        Ok(number) if number > 0 => Ok(Some(number)),
        _ => Err(format!("\"At most {number}\" is no number of entries")),
    }
}

fn text_kind(word: Option<&str>) -> Result<String, String> {
    let word = word.ok_or("a text needs \"Type:\" at the end of its comment")?;
    let id = word.strip_suffix('_').and_then(|prefix| {
        let id = ENTITY_IDS.iter().find(|(known, _)| *known == prefix);
        id.map(|(_, name)| format!("kit_ids::{name}"))
    });
    let other = || TEXTS.iter().find(|(known, _)| *known == word);
    id.or_else(|| other().map(|(_, kind)| (*kind).to_owned()))
        .ok_or(format!("unknown type \"{word}\""))
}

/// The plain type of a field, without list or option.
fn kind(
    source: &Source,
    known: &[String],
    field: &Value,
    word: Option<&str>,
) -> Result<String, String> {
    let named = text(field, "typeName");
    let simple = match text(field, "type") {
        "TYPE_STRING" => return text_kind(word),
        "TYPE_BOOL" => "bool",
        "TYPE_INT32" => "i32",
        "TYPE_UINT32" => "u32",
        "TYPE_INT64" => "i64",
        "TYPE_UINT64" => "u64",
        "TYPE_ENUM" | "TYPE_MESSAGE" => {
            if let Some((_, shared)) = SHARED.iter().find(|(name, _)| *name == named) {
                return Ok((*shared).to_owned());
            }
            if known.iter().any(|name| name == named) {
                return Ok(format!("super::{}", source.local(named)));
            }
            return Err(format!(
                "{named} is neither of this module nor a shared type"
            ));
        }
        other => return Err(format!("{other} has no plain type here")),
    };
    Ok(simple.to_owned())
}

fn field(
    source: &Source,
    known: &[String],
    message: &str,
    value: &Value,
    path: &[usize],
) -> Result<Field, String> {
    let name = text(value, "name");
    let (about, word) = typed(&source.about(path)?);
    let kind = kind(source, known, value, word.as_deref())
        .map_err(|fault| source.fault(message, name, &fault))?;
    let optional = value.get("proto3Optional").is_some();
    let (kind, most) = match text(value, "label") {
        "LABEL_REPEATED" => {
            let most = most(&about).map_err(|fault| source.fault(message, name, &fault))?;
            (format!("Vec<{kind}>"), most)
        }
        _ if optional => (format!("Option<{kind}>"), None),
        _ => (kind, None),
    };
    Ok(Field {
        name: name.to_owned(),
        about,
        kind,
        most,
    })
}

fn message(
    source: &Source,
    known: &[String],
    place: usize,
    value: &Value,
) -> Result<Message, String> {
    let name = text(value, "name");
    let fields = list(value, "field");
    let inner = ["nestedType", "enumType"]
        .iter()
        .any(|m| !list(value, m).is_empty());
    if inner {
        return Err(format!(
            "{}: {name}: write maps and inner types beside it",
            source.name
        ));
    }
    let chosen = |f: &&Value| f.get("oneofIndex").is_some() && f.get("proto3Optional").is_none();
    let choices = fields.iter().filter(chosen).count();
    let one = fields
        .iter()
        .all(|f| f.get("oneofIndex") == Some(&Value::from(0)));
    if choices > 0 && (choices != fields.len() || !one) {
        let fault = "a oneof must be the only content of its message";
        return Err(format!("{}: {name}: {fault}", source.name));
    }
    let read = |(number, value)| field(source, known, name, value, &[4, place, 2, number]);
    Ok(Message {
        name: source.local(name),
        about: source.about(&[4, place])?,
        fields: fields
            .iter()
            .enumerate()
            .map(read)
            .collect::<Result<_, _>>()?,
        choice: choices > 0,
    })
}

/// `LedgerSide` as `LEDGER_SIDE_`.
fn prefix(name: &str) -> String {
    let mut prefix = String::new();
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && !prefix.is_empty() {
            prefix.push('_');
        }
        prefix.push(letter.to_ascii_uppercase());
    }
    prefix + "_"
}

pub(crate) fn codes(source: &Source, place: usize, value: &Value) -> Result<Codes, String> {
    let name = text(value, "name");
    let prefix = prefix(name);
    let mut values = Vec::new();
    for (number, one) in list(value, "value").iter().enumerate() {
        let wire = text(one, "name");
        let code = wire
            .strip_prefix(&prefix)
            .unwrap_or(wire)
            .to_ascii_lowercase();
        if number == 0 && code == "unspecified" {
            continue;
        }
        let about = source.about(&[5, place, 2, number])?;
        values.push((wire.to_owned(), code, about));
    }
    Ok(Codes {
        name: source.local(name),
        about: source.about(&[5, place])?,
        values,
    })
}

pub(crate) fn messages(source: &Source, known: &[String]) -> Result<Vec<Message>, String> {
    let all = list(source.file, "messageType").iter().enumerate();
    all.map(|(place, value)| message(source, known, place, value))
        .collect()
}

/// Whether a type is one of these or leads to one, however deep.
fn leads(
    messages: &[Message],
    seen: &mut BTreeSet<String>,
    kind: &str,
    to: &dyn Fn(&str) -> bool,
) -> bool {
    let plain = kind
        .trim_start_matches("Vec<")
        .trim_start_matches("Option<");
    if to(plain.trim_end_matches('>')) {
        return true;
    }
    let Some((_, name)) = kind.split_once("super::") else {
        return false;
    };
    let name = name.trim_end_matches('>');
    let inner = messages.iter().find(|m| m.name == name);
    let inner = inner.filter(|_| seen.insert(name.to_owned()));
    inner.is_some_and(|m| m.fields.iter().any(|f| leads(messages, seen, &f.kind, to)))
}

/// Whether a request names an entity by its ID, however deep.
pub(crate) fn takes_id(messages: &[Message], request: &Message) -> bool {
    let is_id = |kind: &str| {
        let id = kind.strip_prefix("kit_ids::");
        id.is_some_and(|name| name.ends_with("Id")) || kind == "kit_contract::EntityRef"
    };
    let mut fields = request.fields.iter();
    fields.any(|field| leads(messages, &mut BTreeSet::new(), &field.kind, &is_id))
}

/// Refuses events that hold personal data.
pub(crate) fn without_personal(messages: &[Message], events: &[Message]) -> Result<(), String> {
    for event in events {
        for field in &event.fields {
            if leads(messages, &mut BTreeSet::new(), &field.kind, &|kind| {
                PERSONAL.contains(&kind)
            }) {
                let fault = "an event never holds personal data";
                return Err(format!("{}.{}: {fault}", event.name, field.name));
            }
        }
    }
    Ok(())
}
