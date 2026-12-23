// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What this library may be made of. Without `std` and without other libraries it can reach no
//! network, file, clock or random source, whatever somebody writes into it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The list for `proofs` in `docs/adr/w-0013-dependencies.md` §5.
const LIBRARIES: [&str; 5] = [
    "aws-lc-rs",
    "ciborium",
    "icu_normalizer",
    "subtle",
    "zeroize",
];
const TEST_LIBRARIES: [&str; 1] = ["proptest"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sources(folder: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else {
            let text = std::fs::read_to_string(&path).unwrap();
            found.push((path.display().to_string(), text));
        }
    }
}

/// Every word of the code outside of comments, with `::` and `!` as words of their own.
fn words(text: &str) -> Vec<String> {
    let code = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default());
    let spaced = code.collect::<Vec<_>>().join(" ");
    let mut words = vec![String::new()];
    for letter in spaced.chars() {
        let last = words.last_mut().unwrap();
        if letter.is_alphanumeric() || letter == '_' {
            last.push(letter);
        } else if last.is_empty() {
            continue;
        } else {
            words.push(String::new());
        }
    }
    words
}

/// What a source file does that a pure library does not need.
fn faults(text: &str) -> Vec<&'static str> {
    let words = words(text);
    let has = |word: &str| words.iter().any(|other| other == word);
    let after = |first: &str| {
        let pairs = words.iter().zip(words.iter().skip(1));
        pairs
            .filter(|(one, _)| *one == first)
            .map(|(_, other)| other.clone())
            .collect::<Vec<_>>()
    };
    let mut faults = Vec::new();
    if has("std") {
        faults.push("std");
    }
    if after("extern").iter().any(|word| word != "crate") {
        faults.push("a foreign function");
    }
    if has("rand") || has("SystemRandom") {
        faults.push("a random source");
    }
    for word in [
        "include",
        "include_str",
        "include_bytes",
        "env",
        "option_env",
        "asm",
    ] {
        if text.contains(&format!("{word}!")) {
            faults.push("something from the build");
        }
    }
    if text.contains("path =") {
        faults.push("a source file from elsewhere");
    }
    faults
}

// Verifies: PRF-002, PRF-003.
#[test]
fn the_library_has_no_std_and_no_way_out() {
    let mut files = Vec::new();
    sources(&root().join("src"), &mut files);
    assert!(files.len() > 25);
    for (name, text) in &files {
        assert_eq!(faults(text), Vec::<&str>::new(), "{name}");
    }
    let (_, start) = files
        .iter()
        .find(|(name, _)| name.ends_with("lib.rs"))
        .unwrap();
    assert!(start.contains("\n#![no_std]\n"));
    let outside = start.lines().filter(|line| line.contains("extern crate"));
    assert_eq!(outside.collect::<Vec<_>>(), ["extern crate alloc;"]);
    assert!(!root().join("build.rs").exists());
}

// Verifies: PRF-002. The test above finds what it looks for.
#[test]
fn each_way_out_is_found() {
    for (text, fault) in [
        ("extern crate std;", "std"),
        ("fn a() { ::std::fs::read(\"x\"); }", "std"),
        ("unsafe extern \"C\" { fn a(); }", "a foreign function"),
        ("use aws_lc_rs::rand::SystemRandom;", "a random source"),
        (
            "const A: &str = include_str!(\"x\");",
            "something from the build",
        ),
        (
            "#[path = \"../x.rs\"] mod a;",
            "a source file from elsewhere",
        ),
    ] {
        assert!(faults(text).contains(&fault), "{text}");
    }
    assert_eq!(
        faults("// std is not here\nuse core::fmt;"),
        Vec::<&str>::new()
    );
}

/// The names in a table of the manifest, also where a library has a table of its own.
fn listed(manifest: &str, table: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[') {
            let name = name.trim_end_matches(']');
            inside = name == table;
            if let Some(own) = name.strip_prefix(&format!("{table}.")) {
                names.insert(own.to_owned());
            }
        } else if inside && !line.is_empty() && !line.starts_with('#') {
            let name = line.split(['=', '.']).next().unwrap().trim();
            names.insert(name.to_owned());
        }
    }
    names
}

// Verifies: PRF-002, PRF-003. A library that is not in the list of the decision record is refused
// here, and so is one under another name or only for one system.
#[test]
fn only_the_listed_libraries_are_used() {
    let manifest = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let allowed = LIBRARIES.map(str::to_owned).into();
    assert!(listed(&manifest, "dependencies").is_subset(&allowed));
    let allowed = TEST_LIBRARIES.map(str::to_owned).into();
    assert!(listed(&manifest, "dev-dependencies").is_subset(&allowed));
    assert!(listed(&manifest, "build-dependencies").is_empty());
    for word in [
        "[target",
        "package =",
        "git =",
        "path =",
        "[patch",
        "[replace",
    ] {
        assert!(!manifest.contains(word), "{word}");
    }
    let record = root().join("../docs/adr/w-0013-dependencies.md");
    let record = std::fs::read_to_string(record).unwrap();
    let line = record.lines().find(|line| line.starts_with("| `proofs` |"));
    let named: BTreeSet<String> = line
        .expect("the row of this library")
        .split('`')
        .skip(3)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    assert_eq!(named, LIBRARIES.map(str::to_owned).into());
}
