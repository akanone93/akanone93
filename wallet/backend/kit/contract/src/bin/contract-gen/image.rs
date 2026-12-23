// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reads the interfaces from the image that `buf build` writes. A form that has no plain type
//! is refused, so that nothing reaches a module unread.

use std::collections::BTreeSet;

use kit_contract::{Assurance, ENTITY_IDS, Value};

/// Words after `Type:` for texts that are no entity ID, with their Rust types.
const TEXTS: [(&str, &str); 17] = [
    ("entity", "kit_contract::EntityRef"),
    ("code", "kit_contract::Code"),
    ("uuid", "kit_contract::UuidText"),
    ("hash", "kit_contract::Hash"),
    ("token", "kit_contract::Token"),
    ("decimal", "kit_contract::Decimal"),
    ("duration", "kit_contract::Duration"),
    ("country", "kit_contract::Country"),
    ("language", "kit_contract::Language"),
    ("base64", "kit_contract::Base64"),
    ("web address", "kit_contract::WebAddress"),
    ("personal", PERSONAL),
    ("currency", "kit_money::Currency"),
    ("instant", "kit_ids::Instant"),
    ("business date", "kit_ids::BusinessDate"),
    ("calendar date", "kit_ids::CalendarDate"),
    ("movement reference", "kit_ids::MovementReference"),
];

/// The type of a text of a person.
const PERSONAL: &str = "kit_contract::PersonalText";

/// Messages of `types.proto` that have a plain type.
const SHARED: [(&str, &str); 3] = [
    (".wallet.v1.Money", "kit_money::Money"),
    (".wallet.v1.Ppm", "kit_money::Ppm"),
    (".wallet.v1.Rate", "kit_money::Rate"),
];

#[derive(Debug)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) kind: String,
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

#[derive(Debug)]
pub(crate) struct Method {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) permission: String,
    pub(crate) right: String,
    pub(crate) feature: String,
    pub(crate) assurance: Assurance,
    pub(crate) approval: bool,
    pub(crate) steps: Vec<String>,
}

/// The interface of one module.
#[derive(Debug)]
pub(crate) struct Interface {
    pub(crate) module: String,
    pub(crate) service: String,
    pub(crate) about: String,
    pub(crate) methods: Vec<Method>,
    pub(crate) codes: Vec<Codes>,
    pub(crate) messages: Vec<Message>,
    pub(crate) events: Vec<Message>,
}

fn text<'a>(value: &'a Value, member: &str) -> &'a str {
    value
        .get(member)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn list<'a>(value: &'a Value, member: &str) -> &'a [Value] {
    let items = value.get(member).and_then(Value::as_array);
    items.map_or(&[], Vec::as_slice)
}

/// One `.proto` file with the name of its service, which its messages carry in front.
struct Source<'a> {
    file: &'a Value,
    name: &'a str,
    service: &'a str,
}

impl Source<'_> {
    /// The comment above the thing at a path; refused if there is none.
    fn about(&self, path: &[usize]) -> Result<String, String> {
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

    fn fault(&self, message: &str, field: &str, fault: &str) -> String {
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
    let kind = match text(value, "label") {
        "LABEL_REPEATED" => format!("Vec<{kind}>"),
        _ if optional => format!("Option<{kind}>"),
        _ => kind,
    };
    Ok(Field {
        name: name.to_owned(),
        about,
        kind,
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

fn codes(source: &Source, place: usize, value: &Value) -> Result<Codes, String> {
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

fn method(source: &Source, place: usize, value: &Value) -> Result<Method, String> {
    let name = text(value, "name");
    let fault = |what: &str| source.fault(source.service, name, what);
    for (member, end) in [("inputType", "Request"), ("outputType", "Response")] {
        if text(value, member) != format!(".wallet.v1.{}{name}{end}", source.service) {
            return Err(fault(&format!(
                "needs the message {}{name}{end}",
                source.service
            )));
        }
    }
    let options = value
        .get("options")
        .and_then(|o| o.get("[wallet.v1.declaration]"));
    let declaration = options.ok_or(fault("no declaration"))?;
    let given = |member: &str| {
        let word = declaration.get(member).and_then(Value::as_str);
        word.map(str::to_owned)
            .ok_or(fault(&format!("the declaration lacks {member}")))
    };
    Ok(Method {
        name: name.to_owned(),
        about: source.about(&[6, 0, 2, place])?,
        permission: given("permission")?,
        right: given("right")?,
        feature: given("feature")?,
        assurance: match text(declaration, "assurance") {
            "ASSURANCE_LEVEL_AL0" => Assurance::Al0,
            "ASSURANCE_LEVEL_AL1" => Assurance::Al1,
            "ASSURANCE_LEVEL_AL2" => Assurance::Al2,
            "ASSURANCE_LEVEL_AL3" => Assurance::Al3,
            _ => return Err(fault("the declaration lacks assurance")),
        },
        approval: match text(declaration, "approval") {
            "APPROVAL_REQUIREMENT_NONE" => false,
            "APPROVAL_REQUIREMENT_REQUIRED" => true,
            _ => return Err(fault("the declaration lacks approval")),
        },
        steps: list(declaration, "steps")
            .iter()
            .filter_map(|step| step.as_str().map(str::to_owned))
            .collect(),
    })
}

fn full_names(file: &Value) -> Vec<String> {
    let all = list(file, "messageType")
        .iter()
        .chain(list(file, "enumType"));
    all.map(|kind| format!(".wallet.v1.{}", text(kind, "name")))
        .collect()
}

fn messages(source: &Source, known: &[String]) -> Result<Vec<Message>, String> {
    let all = list(source.file, "messageType").iter().enumerate();
    all.map(|(place, value)| message(source, known, place, value))
        .collect()
}

/// Whether a type leads to a text of a person, however deep.
fn is_personal(messages: &[Message], seen: &mut BTreeSet<String>, kind: &str) -> bool {
    if kind.contains(PERSONAL) {
        return true;
    }
    let Some((_, name)) = kind.split_once("super::") else {
        return false;
    };
    let name = name.trim_end_matches('>');
    let inner = messages.iter().find(|m| m.name == name);
    let inner = inner.filter(|_| seen.insert(name.to_owned()));
    inner.is_some_and(|m| {
        m.fields
            .iter()
            .any(|f| is_personal(messages, seen, &f.kind))
    })
}

/// Refuses events that hold personal data.
fn without_personal(messages: &[Message], events: &[Message]) -> Result<(), String> {
    for event in events {
        for field in &event.fields {
            if is_personal(messages, &mut BTreeSet::new(), &field.kind) {
                let fault = "an event never holds personal data";
                return Err(format!("{}.{}: {fault}", event.name, field.name));
            }
        }
    }
    Ok(())
}

fn interface(files: &[Value], file: &Value, module: &str) -> Result<Interface, String> {
    let name = text(file, "name");
    let [service] = list(file, "service") else {
        return Err(format!("{name}: needs exactly one service"));
    };
    let source = Source {
        file,
        name,
        service: text(service, "name"),
    };
    let known = full_names(file);
    let events_name = name.replace(".proto", "_events.proto");
    let events = files.iter().find(|f| text(f, "name") == events_name);
    let events = events.map_or(Ok(Vec::new()), |file| {
        if !list(file, "enumType").is_empty() || !list(file, "service").is_empty() {
            return Err(format!("{events_name}: holds events only"));
        }
        let source = Source {
            file,
            name: &events_name,
            service: source.service,
        };
        messages(&source, &known)
    })?;
    let own = messages(&source, &known)?;
    without_personal(&own, &events)?;
    let enums = list(file, "enumType").iter().enumerate();
    let methods = list(service, "method").iter().enumerate();
    Ok(Interface {
        module: module.to_owned(),
        service: source.service.to_owned(),
        about: source.about(&[6, 0])?,
        methods: methods
            .map(|(n, m)| method(&source, n, m))
            .collect::<Result<_, _>>()?,
        codes: enums
            .map(|(n, e)| codes(&source, n, e))
            .collect::<Result<_, _>>()?,
        messages: own,
        events,
    })
}

/// Reads every interface of the image: each file `wallet/v1/<module>.proto` with a service.
pub(crate) fn read(image: &str) -> Result<Vec<Interface>, String> {
    let image: Value = serde_json::from_str(image).map_err(|e| format!("image: {e}"))?;
    let files = list(&image, "file");
    let mut found = Vec::new();
    for file in files {
        let name = text(file, "name").strip_prefix("wallet/v1/");
        let Some(name) = name.and_then(|n| n.strip_suffix(".proto")) else {
            continue;
        };
        if !list(file, "service").is_empty() {
            found.push(interface(files, file, &name.replace('_', "-"))?);
        }
    }
    if found.is_empty() {
        return Err("image: no interface".to_owned());
    }
    Ok(found)
}
