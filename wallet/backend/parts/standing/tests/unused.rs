// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module offers and no program uses: work that nobody starts (`unstarted.tsv`) and
//! questions for which a module answers itself that it does not know (`unanswered.tsv`). Both
//! look finished in the module and its tests. The registers only become shorter: a new line in
//! them is a decision.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the test reads the source of modules and programs"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The code of a file, without lines of comments.
fn code(text: &str) -> String {
    let lines = text.lines();
    let code: Vec<_> = lines
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    code.join("\n")
}

fn walk(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() && name != "interface" {
            walk(&path, found);
        } else if path.extension().is_some_and(|end| end == "rs") && !name.contains("tests.") {
            found.push(code(&std::fs::read_to_string(&path).unwrap()));
        }
    }
}

/// The source of every member of `modules` or `parts`, by its folder.
fn members(kind: &str) -> BTreeMap<String, Vec<String>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(Path::new(ROOT).join(kind)).unwrap() {
        let path = entry.unwrap().path();
        let mut files = Vec::new();
        if path.join("src").is_dir() {
            walk(&path.join("src"), &mut files);
        }
        let name = path.file_name().unwrap().to_str().unwrap();
        all.insert(name.to_owned(), files);
    }
    all
}

/// What stands between the first brace of `text` and the one that closes it.
fn block(text: &str) -> &str {
    let Some((_, rest)) = text.split_once('{') else {
        return "";
    };
    let mut open = 1_usize;
    for (at, character) in rest.char_indices() {
        match character {
            '{' => open = open.saturating_add(1),
            '}' => open = open.saturating_sub(1),
            _ => {}
        }
        if open == 0 {
            return rest.split_at(at).0;
        }
    }
    rest
}

fn word(text: &str) -> &str {
    let end = text.find(|c: char| !c.is_alphanumeric() && c != '_');
    text.split_at(end.unwrap_or(text.len())).0
}

/// What follows every place of `mark`, where a word begins there.
fn after<'a>(text: &'a str, mark: &str) -> Vec<&'a str> {
    let begins = |at: usize| {
        let before = text.split_at(at).0.chars().next_back();
        before.is_none_or(|c| !c.is_alphanumeric() && c != '_')
    };
    let found = text.match_indices(mark).filter(|(at, _)| begins(*at));
    let rest = found.map(|(at, _)| text.split_at(at.saturating_add(mark.len())).1);
    rest.collect()
}

/// The functions of a trait that have a body, so that whoever implements it may forget them.
fn with_body(body: &str) -> Vec<String> {
    let mut found = Vec::new();
    for rest in after(body, "fn ") {
        let mut open = 0_usize;
        for character in rest.chars() {
            match character {
                '(' | '[' => open = open.saturating_add(1),
                ')' | ']' => open = open.saturating_sub(1),
                '{' if open == 0 => {
                    found.push(word(rest).to_owned());
                    break;
                }
                ';' if open == 0 => break,
                _ => {}
            }
        }
    }
    found
}

/// The functions that a program gives to a trait of this module, in any of its files.
fn given(files: &[String], module: &str, name: &str) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    let whole = format!("{}::{name}", module.replace('-', "_"));
    let using = format!("use {}::", module.replace('-', "_"));
    for file in files {
        let named = after(file, &using).iter().any(|rest| {
            let list = rest.split(';').next().unwrap_or_default();
            after(list, name).iter().any(|rest| word(rest).is_empty())
        });
        for rest in after(file, "impl") {
            let head = rest.split('{').next().unwrap_or_default();
            let Some((of, _)) = head.split_once(" for ") else {
                continue;
            };
            let of = of.trim_end();
            let of = of.split_once('<').map_or(of, |(before, inside)| {
                if before.trim().is_empty() {
                    inside.rsplit_once("> ").map_or(inside, |(_, of)| of)
                } else {
                    before
                }
            });
            let of = of.trim();
            if of.ends_with(&whole) || (named && of == name) {
                let body = block(rest);
                all.extend(after(body, "fn ").iter().map(|rest| word(rest).to_owned()));
                // Those of the macros `absent!` stand in `ports.tsv` already.
                for rest in after(body, "absent") {
                    let listed = block(rest);
                    let absent = listed
                        .split(['>', ';'])
                        .filter_map(|one| one.split_once('('));
                    all.extend(absent.map(|(name, _)| name.trim().to_owned()));
                }
            }
        }
    }
    all
}

/// The questions that a module answers itself because no program does.
fn unanswered() -> BTreeSet<String> {
    let parts: Vec<String> = members("parts").into_values().flatten().collect();
    let mut found = BTreeSet::new();
    for (module, files) in members("modules") {
        for file in &files {
            for rest in after(file, "pub trait ") {
                let name = word(rest);
                let given = given(&parts, &module, name);
                let forgotten = with_body(block(rest));
                let forgotten = forgotten.iter().filter(|port| !given.contains(*port));
                found.extend(forgotten.map(|port| format!("{module}\t{name}\t{port}")));
            }
        }
    }
    found
}

/// Whether the text calls a function of this name.
fn calls(text: &str, name: &str) -> bool {
    [".", "::"].iter().any(|before| {
        let mark = format!("{before}{name}");
        let all = text.match_indices(&mark);
        let mut rest = all.map(|(at, _)| text.split_at(at.saturating_add(mark.len())).1);
        // `sync::watch::channel` names a module and `self.watch` a field: neither calls it.
        rest.any(|rest| {
            let called = rest.starts_with('(') || *before == "::" && !rest.starts_with("::");
            word(rest).is_empty() && called
        })
    })
}

/// The work of a module that takes the database and no request, and that no program calls; of
/// that in the transaction of a caller, what the module does not call either. Only a program that
/// is built with the module can call it: the same name in another one says nothing.
fn unstarted() -> BTreeSet<String> {
    let programs: Vec<(String, String)> = members("parts")
        .into_iter()
        .map(|(name, files)| {
            let file = format!("{ROOT}/parts/{name}/Cargo.toml");
            (std::fs::read_to_string(file).unwrap(), files.join("\n"))
        })
        .collect();
    let mut found = BTreeSet::new();
    for (module, files) in members("modules") {
        let line = format!("\n{module} = ");
        let with = programs.iter().filter(|(built, _)| built.contains(&line));
        let parts = with.map(|(_, text)| text.as_str());
        let parts = parts.collect::<Vec<_>>().join("\n");
        for file in &files {
            for rest in after(file, "pub async fn ") {
                let head = rest.split('{').next().unwrap_or_default();
                let name = word(rest);
                let work = head.contains("Context") && !head.contains("Admitted");
                let inside = head.contains("Tx<") && !head.contains("Admitted");
                let inside = inside && !files.iter().any(|file| calls(file, name));
                if (work || inside) && !calls(&parts, name) {
                    found.insert(format!("{module}\t{name}"));
                }
            }
        }
    }
    found
}

fn compare(register: &str, found: &BTreeSet<String>) {
    let register = format!("{ROOT}/../registers/parts/{register}");
    let listed = std::fs::read_to_string(&register).unwrap_or_default();
    let listed = listed.lines().filter(|line| !line.starts_with('#'));
    let listed: BTreeSet<String> = listed.map(str::to_owned).collect();
    let new: Vec<_> = found.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(found).collect();
    assert!(
        new.is_empty(),
        "nobody uses it, and it is not listed: {new:#?}"
    );
    assert!(gone.is_empty(), "used by now, take them off: {gone:#?}");
}

#[test]
fn a_forgotten_question_is_found_and_an_answered_one_is_not() {
    let body =
        "fn a(&self) -> [u8; 4] { [0; 4] }\n fn b(&self);\n async fn c() -> Option<()> { None }";
    assert_eq!(with_body(body), ["a", "c"]);
    let own = "use risk::{Later, Ports};\nimpl Ports for X { fn a(&self) {} }";
    let other = "impl trust::Ports for Y { fn c() {} }";
    let wide =
        "impl<T: Ports> risk::Ports for Z<T> { absent! { None => d(&str) -> u8; e() -> u8; } }";
    let files = [own, other, wide].map(str::to_owned);
    let names = |module| {
        given(&files, module, "Ports")
            .into_iter()
            .collect::<Vec<_>>()
    };
    assert_eq!(names("risk"), ["a", "d", "e"]);
    assert_eq!(names("trust"), ["c"]);
}

// Verifies: ARC-105.
#[test]
fn the_register_names_every_question_that_no_program_answers() {
    compare("unanswered.tsv", &unanswered());
}

// Verifies: ARC-107.
#[test]
fn the_register_names_all_work_that_no_program_starts() {
    compare("unstarted.tsv", &unstarted());
}
