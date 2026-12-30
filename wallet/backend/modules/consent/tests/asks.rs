// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every module that asks `consent.Check` says what a no does there.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// How a module writes its question.
const ASKS: [&str; 5] = [
    ".consent(",
    ".bureau_consent(",
    "consent.given(",
    ".may_market(",
    ".consented(",
];

fn scan(folder: &Path, root: &Path, found: &mut BTreeMap<String, usize>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path, root, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            let calls = text
                .lines()
                .map(str::trim_start)
                .filter(|line| !line.starts_with("//"))
                .map(|line| ASKS.iter().filter(|ask| line.contains(**ask)).count())
                .sum::<usize>();
            if calls > 0 {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                found.insert(name, calls);
            }
        }
    }
}

// Verifies: CNS-005.
#[test]
fn every_question_about_consent_is_listed_with_what_a_no_does() {
    let consent = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = consent.parent().unwrap();
    let mut found = BTreeMap::new();
    for module in fs::read_dir(root).unwrap() {
        let module = module.unwrap().path();
        if module != consent && module.join("src").is_dir() {
            scan(&module.join("src"), root, &mut found);
        }
    }
    let listed: BTreeMap<String, usize> = fs::read_to_string(consent.join("asks.tsv"))
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [file, calls, purpose, on_no] = fields[..] else {
                panic!("four fields: {line}");
            };
            assert!(!purpose.is_empty() && !on_no.is_empty(), "{line}");
            (file.to_owned(), calls.parse().unwrap())
        })
        .collect();
    assert_eq!(found, listed, "asks.tsv and the code differ");
}
