// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A part of the edge can be taken over from outside, so it has nothing to take: no way to a
//! database, no module that holds data, and nothing written down (`ARC-080`).
#![allow(
    clippy::disallowed_types,
    clippy::expect_used,
    reason = "a test fails loudly, and only the build tool knows what is linked"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const EDGE: [&str; 4] = ["api", "callback", "portal", "business"];

/// What opens a connection to a database.
const DATABASES: [&str; 3] = ["kit-db", "kit-program", "tokio-postgres"];

fn backend() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The name of a part, as its program is built.
fn package(part: &str) -> String {
    let own = backend().join("parts").join(part).join("Cargo.toml");
    let text = fs::read_to_string(own).expect("the part has a manifest");
    let name = text.lines().find_map(|line| line.strip_prefix("name = "));
    name.expect("a name").trim_matches('"').to_owned()
}

/// Everything that is linked into the program of a part, with the folder of our own code.
fn linked(package: &str) -> BTreeSet<(String, Option<PathBuf>)> {
    let words = ["tree", "--offline", "--edges", "normal", "--prefix", "none"];
    let mut tree = Command::new(env!("CARGO"));
    let tree = tree.args(words).args(["-p", package]);
    let done = tree.current_dir(backend()).output().expect("cargo runs");
    assert!(done.status.success(), "{package}");
    let text = String::from_utf8(done.stdout).expect("names are text");
    let of = |line: &str| {
        let name = line.split(' ').next()?.to_owned();
        let own = line.split(['(', ')']).nth(1);
        Some((
            name,
            own.filter(|at| at.starts_with('/')).map(PathBuf::from),
        ))
    };
    text.lines().filter_map(of).collect()
}

/// The lines of our own code in this folder that write to a disk, without tests.
fn writes(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("a folder of code") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            // A program beside the library is not linked into the part.
            if !path.ends_with("src/bin") {
                writes(&path, found);
            }
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_default();
        let text = text.split("#[cfg(test)]").next().unwrap_or_default();
        let ways = [
            "fs::write",
            "File::create",
            "OpenOptions",
            "fs::copy",
            "create_dir",
        ];
        let hit = text
            .lines()
            .filter(|line| ways.iter().any(|way| line.contains(way)));
        found.extend(hit.map(|line| format!("{}: {}", path.display(), line.trim())));
    }
}

// Verifies: ARC-080 (S).
#[test]
fn a_part_of_the_edge_holds_no_database_and_writes_nothing_down() {
    let modules: BTreeSet<String> = fs::read_dir(backend().join("modules"))
        .expect("the modules")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    for part in EDGE {
        let linked = linked(&package(part));
        assert!(linked.len() > 5, "{part}: the tool has listed too little");
        for (name, own) in &linked {
            assert!(!DATABASES.contains(&name.as_str()), "{part} links {name}");
            assert!(!modules.contains(name), "{part} links the module {name}");
            let Some(own) = own else { continue };
            let mut found = Vec::new();
            writes(&own.join("src"), &mut found);
            assert!(found.is_empty(), "{part}: {found:#?}");
        }
    }
}

/// The files below this folder whose name ends so, without build output and tests.
fn files(folder: &Path, end: &str, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if path.is_dir() {
            if !["target", "tests"].contains(&name) {
                files(&path, end, found);
            }
        } else if name.ends_with(end) {
            found.push(path);
        }
    }
}

// Verifies: STF-051.
#[test]
fn the_assistant_has_no_right_and_its_answer_is_words_only() {
    let wallet = backend().join("..");
    let mut named = Vec::new();
    files(&wallet.join("registers/rights"), ".json", &mut named);
    files(&wallet.join("registers/calls"), ".tsv", &mut named);
    files(&backend().join("modules"), "operations.rs", &mut named);
    assert!(named.len() > 60, "too little has been read");
    for path in named {
        let text = fs::read_to_string(&path).expect("text").to_lowercase();
        // `AddAssistant` is a person who helps an agent, not the automatic assistant.
        let text = text
            .replace("addassistant", "")
            .replace("removeassistant", "");
        let word = ["\"assistant", "\tassistant", "assistant."];
        assert!(
            word.iter().all(|word| !text.contains(word)),
            "{}",
            path.display()
        );
    }
    let own = backend().join("modules/support/src/assistant.rs");
    let own = fs::read_to_string(own).expect("the assistant");
    let answer = own.split("pub enum AssistantAnswer {").nth(1);
    let answer = answer.and_then(|rest| rest.split("\n}").next());
    let fields: Vec<&str> = answer
        .expect("the answer")
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("///"))
        .filter_map(|line| line.split_once(':').map(|(field, _)| field))
        .collect();
    assert_eq!(fields, ["text", "used_sources", "confidence"]);
}

/// Where the check of a certificate is our own, and why that is lawful: the line inside a cell
/// and the one to the guard,
/// where both ends hold a certificate of the authority of the cell, speak TLS 1.3 only, and are
/// proven by the chain and the name of the part that the certificate carries.
const OWN_CHECKS: [&str; 3] = [
    "kit/wire/src/tls.rs",
    "parts/api/src/connect.rs",
    "guard/door/src/tls.rs",
];

// Verifies: CNX-075.
#[test]
fn no_code_and_no_setting_switches_the_check_of_a_certificate_off() {
    let wallet = backend().join("..");
    let mut code = Vec::new();
    for folder in ["backend", "proofs", "guard", "watch", "connectors"] {
        files(&wallet.join(folder), ".rs", &mut code);
        files(&wallet.join(folder), "Cargo.toml", &mut code);
    }
    assert!(code.len() > 500, "too little has been read");
    let never = [
        "danger_accept",
        "insecure",
        "skip_verif",
        // rustls has nothing below TLS 1.2; a library that has would name it so.
        "TLSv1_0",
        "TLSv1_1",
        "min_tls_version",
    ];
    let own = ["dangerous()", "CertVerifier"];
    for path in code {
        if path.ends_with("standing/tests/edge.rs") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("text");
        let lawful = OWN_CHECKS.iter().any(|file| path.ends_with(file));
        for word in never {
            assert!(!text.contains(word), "{}: {word}", path.display());
        }
        for word in own {
            assert!(lawful || !text.contains(word), "{}: {word}", path.display());
        }
    }
    let mut settings = Vec::new();
    files(&wallet.join("registers/settings"), ".json", &mut settings);
    assert!(settings.len() > 10, "too little has been read");
    for path in settings {
        let text = fs::read_to_string(&path).expect("text").to_lowercase();
        for word in ["tls", "insecure", "certificate_check", "verifycertificate"] {
            assert!(!text.contains(word), "{}: {word}", path.display());
        }
    }
}
