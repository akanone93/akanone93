// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! No crate of the workspace reaches the storage of another module or passes by this crate.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

const GROUPS: [&str; 7] = [
    "kit",
    "tools",
    "modules",
    "parts",
    "connectors",
    "fakes",
    "tests",
];
const LIBRARIES: [&str; 3] = ["tokio-postgres", "deadpool-postgres", "postgres-protocol"];

/// One crate: its folder, its manifest and all its code.
struct Source {
    folder: String,
    manifest: String,
    code: String,
}

/// What the crates do that they must not do.
fn findings(crates: &[Source]) -> Vec<String> {
    let mut found = Vec::new();
    let mut owners: BTreeMap<&str, &str> = BTreeMap::new();
    for Source {
        folder,
        manifest,
        code,
    } in crates
    {
        if folder != "kit/db" {
            for library in LIBRARIES {
                // The test of the first payment opens the database of the PIN service,
                // which is of the other workspace and has its own. The judge of the crash
                // tests looks at the database from outside, past the program that it kills.
                // The server of the tests prepares databases before any module exists; below,
                // no crate takes it for its product code.
                let tests = ["tests/payment", "tools/crash", "kit/testdb"];
                if tests.contains(&folder.as_str()) && library == "tokio-postgres" {
                    continue;
                }
                if manifest
                    .lines()
                    .any(|line| line.trim_start().starts_with(library))
                {
                    found.push(format!("{folder} uses {library}"));
                }
            }
        }
        let product = manifest.split("[dev-dependencies]").next();
        if !folder.starts_with("tests/")
            && folder != "tools/crash"
            && product.is_some_and(|own| own.contains("\nkit-testdb"))
        {
            found.push(format!("{folder} takes the server of the tests"));
        }
        let modules = code.split("module = \"").skip(1);
        let names = modules.filter_map(|rest| {
            rest.split_once('"')
                .filter(|(_, rest)| rest.starts_with(", list ="))
                .map(|(name, _)| name)
        });
        // Declared as a type for the shared crates.
        let types = code.split("module!(").skip(1).filter_map(|rest| {
            let (_, rest) = rest.split_once("= \"")?;
            rest.split_once('"').map(|(name, _)| name)
        });
        for name in types {
            let owner = *owners.entry(name).or_insert(folder);
            if owner != folder {
                found.push(format!(
                    "{folder} takes the place of {name}, which {owner} owns"
                ));
            }
        }
        for name in names {
            let owner = *owners.entry(name).or_insert(folder);
            if owner != folder {
                found.push(format!(
                    "{folder} uses the storage of {name}, which {owner} owns"
                ));
            }
            if !code.contains("check_queries(") {
                found.push(format!("{folder} never checks the queries of {name}"));
            }
        }
    }
    found
}

fn add_code(folder: &Path, code: &mut String) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            add_code(&path, code);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            writeln!(code, "{}", std::fs::read_to_string(path).unwrap()).unwrap();
        }
    }
}

fn workspace() -> Vec<Source> {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut crates = Vec::new();
    for group in GROUPS {
        let Ok(folders) = std::fs::read_dir(backend.join(group)) else {
            continue;
        };
        let mut folders: Vec<PathBuf> = folders.map(|entry| entry.unwrap().path()).collect();
        folders.sort();
        for folder in folders {
            let Ok(manifest) = std::fs::read_to_string(folder.join("Cargo.toml")) else {
                continue;
            };
            let mut code = String::new();
            add_code(&folder, &mut code);
            let name = folder.file_name().unwrap().to_string_lossy();
            crates.push(Source {
                folder: format!("{group}/{name}"),
                manifest,
                code,
            });
        }
    }
    crates
}

// Verifies: ARC-003, SCR-054.
#[test]
fn no_crate_uses_the_storage_of_another_module() {
    let crates = workspace();
    assert!(crates.iter().any(|source| source.folder == "kit/db"));
    assert_eq!(findings(&crates), [""; 0]);
}

// Verifies: ARC-003, SCR-054.
#[test]
fn a_crate_that_passes_by_the_rules_is_found() {
    let source = |folder: &str, manifest: &str, code: &str| Source {
        folder: folder.to_owned(),
        manifest: manifest.to_owned(),
        code: code.to_owned(),
    };
    let checked = "queries! { module = \"ledger\", list = ALL; } check_queries(&mut ctx, ALL)";
    let unchecked = "queries! { module = \"cards\", list = ALL; }";
    let crates = [
        source("modules/ledger", "[dependencies]\nkit-db = {}", checked),
        source("modules/movement", "tokio-postgres = \"0.7\"", checked),
        source("modules/cards", "", unchecked),
        source("tests/payment", "tokio-postgres = \"0.7\"", ""),
        source("tests/payment", "deadpool-postgres = \"0.15\"", ""),
        source(
            "modules/risk",
            "",
            "kit_db::module!(pub(crate) Own = \"cards\");",
        ),
    ];
    assert_eq!(
        findings(&crates),
        [
            "modules/movement uses tokio-postgres",
            "modules/movement uses the storage of ledger, which modules/ledger owns",
            "modules/cards never checks the queries of cards",
            "tests/payment uses deadpool-postgres",
            "modules/risk takes the place of cards, which modules/cards owns",
        ]
    );
}
