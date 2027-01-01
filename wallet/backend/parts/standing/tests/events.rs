// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who gets the events of whom (`ARC-106`). A module lists its receivers, the receiver believes
//! the senders of the table in `kit-request`, and a program has to send and to take. Where one
//! of the four is missing, no event arrives and nobody notices, so that the register names each
//! such pair. It can only become shorter.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the test reads the source of the modules and programs"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kit_contract::Module;

const BACKEND: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

type Pairs = BTreeSet<(String, String)>;

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|end| end == "rs") {
            found.push(path);
        }
    }
}

/// The text of the sources below `modules` or `parts`.
fn text(of: &str) -> Vec<String> {
    let mut files = Vec::new();
    for one in std::fs::read_dir(format!("{BACKEND}/{of}")).unwrap() {
        let source = one.unwrap().path().join("src");
        if source.is_dir() {
            sources(&source, &mut files);
        }
    }
    let read = |file: &PathBuf| std::fs::read_to_string(file).unwrap();
    files.iter().map(read).collect()
}

/// The type of the events in `published!`, the name of the module, and its receivers.
fn published(text: &str) -> Option<(&str, &str, Vec<&str>)> {
    let (_, rest) = text.split_once("kit_events::published!(")?;
    let (event, rest) = rest.split_once(": source = \"")?;
    let (source, rest) = rest.split_once('"')?;
    let (list, _) = rest.split_once("]);")?;
    let before = list.split("=>").filter_map(|one| {
        let (_, name) = one.trim_end().strip_suffix('"')?.rsplit_once('"')?;
        Some(name)
    });
    // The text after the last arrow ends with a type and not with a receiver.
    let mut names: Vec<&str> = before.collect();
    names.truncate(list.matches("=>").count());
    Some((event, source, names))
}

#[test]
fn the_receivers_of_a_module_are_found() {
    let text = "kit_events::published!(AEvent: source = \"a\", module = S, subscribers = [\n\
                \"b\" => [\"a.x.v1\", \"a.y.v1\"],\n\"c\" => [\"a.x.v1\"],\n]);";
    assert_eq!(published(text), Some(("AEvent", "a", vec!["b", "c"])));
    let none = "kit_events::published!(AEvent: source = \"a\", module = S, subscribers = []);";
    assert_eq!(published(none), Some(("AEvent", "a", vec![])));
}

// Verifies: ARC-106.
#[test]
fn an_event_reaches_everybody_whom_its_module_names() {
    let (modules, parts) = (text("modules"), text("parts"));
    let programs = |what: &str| parts.iter().any(|text| text.contains(what));
    // The program of the engine composes its modules and serves them itself.
    let takes = |to: Module| programs(&format!("receives(Module::{to:?},"));
    let mut named = Pairs::new();
    let mut sent = Pairs::new();
    for text in &modules {
        let Some((event, source, receivers)) = published(text) else {
            continue;
        };
        let sends = programs(&format!("::{event}>("));
        for receiver in receivers {
            let pair = (source.to_owned(), receiver.to_owned());
            if sends {
                sent.insert(pair.clone());
            }
            named.insert(pair);
        }
    }
    let believed: Pairs = Module::ALL
        .iter()
        .flat_map(|to| {
            let from = kit_request::senders_to(*to);
            from.map(|from| (from.name().to_owned(), to.name().to_owned()))
        })
        .collect();
    let unbelieved: Vec<_> = named.difference(&believed).collect();
    assert!(unbelieved.is_empty(), "refused at arrival: {unbelieved:?}");

    let missing: BTreeSet<String> = believed
        .iter()
        .filter(|pair| {
            let mut all = Module::ALL.iter();
            let to = all.find(|module| module.name() == pair.1).unwrap();
            !sent.contains(pair) || !takes(*to)
        })
        .map(|(from, to)| format!("{from}\t{to}"))
        .collect();
    let register = format!("{BACKEND}/../registers/parts/events.tsv");
    let listed = std::fs::read_to_string(register).unwrap();
    let listed: BTreeSet<String> = listed
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = missing.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&missing).collect();
    assert!(new.is_empty(), "do not arrive and are not listed: {new:?}");
    assert!(gone.is_empty(), "arrive by now, take them off: {gone:?}");
}

/// The events that messages.md §15 names in its first column.
fn rules() -> BTreeSet<String> {
    let text = std::fs::read_to_string(format!("{BACKEND}/../docs/modules/messages.md")).unwrap();
    let (_, table) = text.split_once("\n## 15. ").unwrap();
    let first = |line: &str| {
        line.strip_prefix("| ")?
            .split_once(" |")
            .map(|(f, _)| f.to_owned())
    };
    let cells: Vec<String> = table.lines().filter_map(first).collect();
    let names = cells
        .iter()
        .flat_map(|cell| cell.split('`').skip(1).step_by(2));
    let event = |name: &&str| name.contains('.') && *name != "message.Send";
    names.filter(event).map(str::to_owned).collect()
}

// Verifies: MSG-001.
#[test]
fn an_event_with_a_rule_reaches_the_messages_or_is_listed() {
    let mut told = BTreeSet::new();
    for text in text("modules") {
        let Some((_, list)) = text.split_once("kit_events::published!(") else {
            continue;
        };
        let (list, _) = list.split_once("]);").unwrap();
        let Some((_, list)) = list.split_once("\"messages\" => [") else {
            continue;
        };
        let (list, _) = list.split_once(']').unwrap_or((list, ""));
        let names = list.split('"').skip(1).step_by(2);
        told.extend(names.filter_map(|name| Some(name.strip_suffix(".v1")?.to_owned())));
    }
    let silent: BTreeSet<String> = rules().difference(&told).cloned().collect();
    let register = format!("{BACKEND}/../registers/parts/silent.tsv");
    let listed = std::fs::read_to_string(register).unwrap();
    let listed: BTreeSet<String> = listed
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = silent.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&silent).collect();
    assert!(new.is_empty(), "tell nobody and are not listed: {new:?}");
    assert!(gone.is_empty(), "are told by now, take them off: {gone:?}");
}
