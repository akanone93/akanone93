// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Compares the column `Content` of an event with the fields of its message. The column holds
//! words, so the comparison is one of words: each thing that it names needs a field whose name,
//! comment or type shares a word with it, and each field needs a thing.

use std::collections::BTreeSet;

use crate::document::Event;
use crate::fields::{Field, Message};

/// Words that say nothing about a field.
const EMPTY: [&str; 19] = [
    "id", "of", "and", "or", "the", "a", "an", "in", "at", "to", "is", "it", "type", "that",
    "with", "for", "from", "one", "each",
];

/// The words of a text in lower case, without their plural ending.
fn words(text: &str) -> BTreeSet<String> {
    let mut spaced = String::new();
    let mut was_small = false;
    for letter in text.chars() {
        if was_small && letter.is_ascii_uppercase() {
            spaced.push(' ');
        }
        was_small = letter.is_ascii_lowercase();
        spaced.push(letter.to_ascii_lowercase());
    }
    let split = spaced.split(|c: char| !c.is_ascii_alphanumeric());
    let singular = |word: &str| {
        let short = word.strip_suffix("ies").map(|stem| format!("{stem}y"));
        short.unwrap_or_else(|| word.strip_suffix('s').unwrap_or(word).to_owned())
    };
    let kept = split.filter(|word| !word.is_empty() && !EMPTY.contains(word));
    kept.map(singular).collect()
}

/// The things that a content names: between commas, semicolons, `and` and `or`.
fn things(content: &str) -> Vec<String> {
    let even = content.replace(" and ", ",").replace(" or ", ",");
    let all = even.split([',', ';', '(', ')']).map(str::trim);
    all.filter(|thing| !words(thing).is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether an identifier alone stands for a field: `ID` for the only `…_id` of the message.
fn is_id(thing: &str) -> bool {
    thing.split(' ').any(|word| ["ID", "IDs"].contains(&word)) && words(thing).is_empty()
}

fn of_field(messages: &[Message], field: &Field) -> BTreeSet<String> {
    let mut all = words(&field.name);
    all.extend(words(&field.about));
    let kind = field.kind.rsplit("::").next().unwrap_or_default();
    all.extend(words(match kind.trim_end_matches('>') {
        "Money" => "amount",
        "Instant" => "time",
        kind => kind,
    }));
    let inner = field.kind.split("super::").nth(1);
    let inner = inner.map(|name| name.trim_end_matches('>'));
    let inner = messages.iter().find(|m| Some(m.name.as_str()) == inner);
    for field in inner.map_or(&[][..], |message| &message.fields) {
        all.extend(words(&field.name));
        all.extend(words(&field.about));
    }
    all
}

/// Findings for the events of one row, each with its message. Something that only one of
/// several events carries needs a field in that one.
pub(crate) fn findings(event: &Event, own: &[&Message], messages: &[Message]) -> Vec<String> {
    let things = things(&event.content);
    let only_ids = is_id(&event.content);
    let mut found = Vec::new();
    let fields: Vec<(&Message, &Field, BTreeSet<String>)> = own
        .iter()
        .flat_map(|message| message.fields.iter().map(move |field| (*message, field)))
        .map(|(message, field)| (message, field, of_field(messages, field)))
        .collect();
    for thing in &things {
        let wanted = words(thing);
        if !fields.iter().any(|(_, _, has)| !has.is_disjoint(&wanted)) {
            let names: Vec<&str> = own.iter().map(|m| m.name.as_str()).collect();
            let names = names.join(", ");
            found.push(format!("{names}: no field for \"{thing}\" of the document"));
        }
    }
    for (message, field, has) in &fields {
        let named = things.iter().any(|thing| !has.is_disjoint(&words(thing)));
        let is_named = named || only_ids && field.name.ends_with("_id");
        if !is_named {
            let (message, field) = (&message.name, &field.name);
            found.push(format!(
                "{message}.{field}: the document does not name it as content"
            ));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(fields: &[(&str, &str, &str)]) -> Message {
        let field = |(name, about, kind): &(&str, &str, &str)| Field {
            name: (*name).to_owned(),
            about: (*about).to_owned(),
            kind: (*kind).to_owned(),
            most: None,
        };
        Message {
            name: "NoteWritten".to_owned(),
            about: String::new(),
            fields: fields.iter().map(field).collect(),
            choice: false,
        }
    }

    fn compared(content: &str, fields: &[(&str, &str, &str)]) -> Vec<String> {
        let event = Event {
            names: vec!["written".to_owned()],
            content: content.to_owned(),
        };
        findings(&event, &[&message(fields)], &[])
    }

    // Verifies: DLV-004, ARC-070.
    #[test]
    fn a_field_that_the_document_does_not_name_is_found_and_the_other_way_round() {
        let id = ("note_id", "The note.", "kit_ids::NoteId");
        let sum = ("total", "What was paid.", "kit_money::Money");
        let day = ("due_on", "When.", "kit_ids::BusinessDate");
        assert_eq!(
            compared("Note ID, amount, date", &[id, sum, day]),
            Vec::<String>::new()
        );
        assert_eq!(compared("ID", &[id]), Vec::<String>::new());
        let missing = compared("Note ID, reason code", &[id]);
        let wanted = "NoteWritten: no field for \"reason code\" of the document";
        assert_eq!(missing, [wanted]);
        let surplus = compared("Note ID", &[id, sum]);
        let wanted = "NoteWritten.total: the document does not name it as content";
        assert_eq!(surplus, [wanted]);
    }
}
