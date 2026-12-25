// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every event type of every module has a schema without personal or secret fields, a defining
//! module and an example. A field that says nothing about its content is refused too.
#![allow(clippy::unwrap_used, reason = "tests may stop")]

use std::collections::BTreeMap;
use std::path::Path;

use kit_events::{Envelope, Value};

/// The kinds of text that an event may hold. Texts of persons, tokens, addresses and bytes of
/// unknown content are missing on purpose.
const TEXTS: [&str; 12] = [
    "business date",
    "code",
    "country",
    "currency",
    "decimal",
    "duration",
    "entity",
    "hash",
    "instant",
    "language",
    "movement reference",
    "uuid",
];
/// The shared messages that an event may hold; the names and places of persons are missing.
const SHARED: [&str; 3] = ["Money", "Ppm", "Rate"];
const NUMBERS: [&str; 5] = ["bool", "int32", "int64", "uint32", "uint64"];

struct Field {
    name: String,
    kind: String,
    comment: String,
}

#[derive(Default)]
struct Schema {
    messages: BTreeMap<String, (String, Vec<Field>)>,
    enums: Vec<String>,
}

/// Reads messages and enumerations as the generator of the interfaces lays them out: one field
/// in each line, with its comment above.
fn read_schema(text: &str, into: &mut Schema) {
    let (mut comment, mut open) = (String::new(), None::<String>);
    for line in text.lines().map(str::trim) {
        if let Some(more) = line.strip_prefix("//") {
            comment.push_str(more);
        } else if let Some(rest) = line.strip_prefix("message ") {
            let name = rest.split(' ').next().unwrap().to_owned();
            let entry = (std::mem::take(&mut comment), Vec::new());
            into.messages.insert(name.clone(), entry);
            open = (!line.ends_with('}')).then_some(name);
        } else if let Some(rest) = line.strip_prefix("enum ") {
            into.enums.push(rest.split(' ').next().unwrap().to_owned());
        } else if line == "}" {
            open = None;
        } else if let (Some(message), true) = (&open, line.contains(" = ")) {
            let words: Vec<&str> = line.split(' ').collect();
            let [kind @ .., name, _, _] = words.as_slice() else {
                continue;
            };
            let field = Field {
                name: (*name).to_owned(),
                kind: kind.join(" "),
                comment: std::mem::take(&mut comment),
            };
            into.messages.get_mut(message).unwrap().1.push(field);
        } else {
            comment.clear();
        }
    }
}

fn is_prefix(word: &str) -> bool {
    word.len() == 4 && word.ends_with('_')
}

/// What is wrong with the fields of a message and of the messages inside it.
fn field_findings(schema: &Schema, message: &str, path: &str, found: &mut Vec<String>) {
    let Some((_, fields)) = schema.messages.get(message) else {
        found.push(format!("{path}: {message} is not known"));
        return;
    };
    for field in fields {
        let place = format!("{path}.{}", field.name);
        let kind = field.kind.trim_start_matches("repeated ");
        let kind = kind.trim_start_matches("optional ");
        if NUMBERS.contains(&kind)
            || SHARED.contains(&kind)
            || schema.enums.iter().any(|known| known == kind)
        {
            continue;
        }
        if kind != "string" {
            let shared = ["Location", "Name"].contains(&kind) || kind == "bytes";
            if shared || path.split('.').count() > 5 {
                found.push(format!("{place}: {kind} cannot stand in an event"));
            } else {
                field_findings(schema, kind, &place, found);
            }
            continue;
        }
        let word = field
            .comment
            .rsplit_once("Type: ")
            .map(|(_, rest)| rest.trim_end_matches('.'));
        if !word.is_some_and(|word| TEXTS.contains(&word) || is_prefix(word)) {
            let word = word.unwrap_or("nothing said");
            found.push(format!(
                "{place}: text with {word} cannot stand in an event"
            ));
        }
    }
}

/// The name of the type that an event message declares in its comment, as `ledger.dayClosed`.
fn declared_type(comment: &str) -> Option<&str> {
    let (name, _) = comment.trim().split_once(": ")?;
    let (module, event) = name.split_once('.')?;
    let word = |text: &str| !text.is_empty() && text.chars().all(char::is_alphanumeric);
    (word(module) && word(event)).then_some(name)
}

fn camel(name: &str) -> String {
    let mut words = name.split('_');
    let mut result = words.next().unwrap().to_owned();
    for word in words {
        let (first, rest) = word.split_at(1);
        result.push_str(&first.to_uppercase());
        result.push_str(rest);
    }
    result
}

/// What is wrong with the events of one file, given the example of each event.
fn event_findings(
    schema: &Schema,
    events: &Schema,
    example: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    for (message, (comment, fields)) in &events.messages {
        let Some(name) = declared_type(comment) else {
            found.push(format!("{message}: names no type"));
            continue;
        };
        field_findings(schema, message, name, &mut found);
        let Some(text) = example(name.split_once('.').unwrap().1) else {
            found.push(format!("{name}: has no example"));
            continue;
        };
        let envelope = match Envelope::read(text.as_bytes()) {
            Ok(envelope) if envelope.kind() == format!("{name}.v1") => envelope,
            Ok(envelope) => {
                found.push(format!("{name}: its example is of {}", envelope.kind()));
                continue;
            }
            Err(refused) => {
                found.push(format!("{name}: its example is refused, {refused}"));
                continue;
            }
        };
        let json: Value = serde_json::from_str(&envelope.to_json()).unwrap();
        for key in json.get("data").and_then(Value::as_object).unwrap().keys() {
            if !fields.iter().any(|field| camel(&field.name) == *key) {
                found.push(format!("{name}: its example has the unknown field {key}"));
            }
        }
    }
    found
}

// Verifies: ARC-070, ARC-071.
#[test]
fn every_event_of_the_repository_has_a_clean_schema_and_an_example() {
    let wallet = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let folder = wallet.join("proto/wallet/v1");
    let mut schema = Schema::default();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if let Some(name) = name.strip_suffix(".proto") {
            let text = std::fs::read_to_string(&path).unwrap();
            read_schema(&text, &mut schema);
            if let Some(module) = name.strip_suffix("_events") {
                files.push((module.to_owned(), text));
            }
        }
    }
    assert!(
        files.len() >= 2,
        "the events of ledger and wallets at least"
    );
    let mut found = Vec::new();
    for (module, text) in files {
        let mut events = Schema::default();
        read_schema(&text, &mut events);
        assert!(!events.messages.is_empty(), "{module}");
        let samples = wallet.join("registers/samples").join(&module);
        let example =
            |event: &str| std::fs::read_to_string(samples.join(format!("{event}.json"))).ok();
        let of_module = event_findings(&schema, &events, example).into_iter();
        found.extend(of_module.map(|finding| format!("{module}: {finding}")));
    }
    assert_eq!(found, [""; 0]);
}

// Verifies: ARC-070, ARC-071.
#[test]
fn a_schema_with_a_field_of_a_person_is_refused() {
    let text = "
        // sample.moved: something moved.
        message SampleMoved {
          // The receiver. Type: pty_.
          string party_id = 1;
          // How the receiver is called. Type: personal.
          string display_name = 2;
          // Proof of the sender. Type: token.
          string code = 3;
          // Says nothing.
          string note = 4;
          // The whole name.
          Name name = 5;
          // Any content.
          bytes content = 6;
          // Inside another message.
          repeated SampleLine lines = 7;
        }

        // Has no type.
        message SampleLine {
          // Where. Type: web address.
          string address = 1;
          // Not known.
          Unknown other = 2;
          // How often.
          int64 count = 3;
        }";
    let mut schema = Schema::default();
    read_schema(text, &mut schema);
    let found = event_findings(&schema, &schema, |_| None);
    assert_eq!(
        found,
        [
            "SampleLine: names no type",
            "sample.moved.display_name: text with personal cannot stand in an event",
            "sample.moved.code: text with token cannot stand in an event",
            "sample.moved.note: text with nothing said cannot stand in an event",
            "sample.moved.name: Name cannot stand in an event",
            "sample.moved.content: bytes cannot stand in an event",
            "sample.moved.lines.address: text with web address cannot stand in an event",
            "sample.moved.lines.other: Unknown is not known",
            "sample.moved: has no example",
        ]
    );
}
