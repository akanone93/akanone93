// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of ports without another side is what the source says. It can only become
//! shorter: a new line in it is a decision.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the test reads the source of the programs"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PARTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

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

/// The functions that stand in the macros `absent!` and `absent_boxed!` of a file.
fn absent(text: &str) -> Vec<String> {
    let code: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    let code = code.join("\n");
    let mut found = Vec::new();
    for opening in ["absent! {", "absent_boxed! {"] {
        for (_, rest) in code.match_indices(opening).map(|(at, _)| code.split_at(at)) {
            let (_, body) = rest.split_once("=>").unwrap();
            // Only the types of the functions follow, and none of them holds a brace.
            let (body, _) = body.split_once('}').unwrap();
            // The length of an array is no end of a function.
            let body = body.replace("; ", " ");
            let names = body.split(';').filter_map(|one| one.split_once('('));
            found.extend(names.map(|(name, _)| name.trim().to_owned()));
        }
    }
    found
}

#[test]
fn a_port_is_found_in_one_line_and_in_many() {
    let one = "    absent! { Err(Down) => mandate(&str) -> Answered<bool>; }";
    assert_eq!(absent(one), ["mandate"]);
    let many = "absent_boxed! { None =>\n  // A word; and (more).\n  a(&'a str, [u8; 16]) -> X<'a, ()>;\n\
                b_2() -> Y;\n}\nfn c() {}";
    assert_eq!(absent(many), ["a", "b_2"]);
}

// Verifies: ARC-105.
#[test]
fn the_register_names_every_port_without_another_side() {
    let mut files = Vec::new();
    for part in std::fs::read_dir(PARTS).unwrap() {
        let source = part.unwrap().path().join("src");
        if source.is_dir() {
            sources(&source, &mut files);
        }
    }
    let mut found = BTreeSet::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        let name = file.strip_prefix(PARTS).unwrap().to_str().unwrap();
        found.extend(absent(&text).iter().map(|port| format!("{name}\t{port}")));
    }
    let register = format!("{PARTS}/../../registers/parts/ports.tsv");
    let listed = std::fs::read_to_string(register).unwrap();
    let listed: BTreeSet<String> = listed
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = found.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&found).collect();
    assert!(
        new.is_empty(),
        "without another side and not listed: {new:?}"
    );
    assert!(gone.is_empty(), "answered by now, take them off: {gone:?}");
}
