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
