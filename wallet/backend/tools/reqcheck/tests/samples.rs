// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every check has a faulty sample, and the sample gives its finding and nothing else.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use reqcheck::checks;
use reqcheck::docs::Documents;
use reqcheck::evidence::Evidence;
use reqcheck::tree::Tree;

/// The findings of one sample, as "check ID".
fn findings(sample: &Path) -> Vec<String> {
    let tree = Tree::load(sample).unwrap();
    let results: Vec<(String, String)> = std::fs::read_to_string(sample.join("results.xml"))
        .into_iter()
        .map(|xml| ("results.xml".to_owned(), xml))
        .collect();
    let evidence = Evidence::read(&tree, &results, Some("now")).unwrap();
    // RC-15 judges only for a release.
    let strict = sample.ends_with("rc15");
    let found = checks::run(&tree, &Documents::read(&tree), &evidence, strict);
    found
        .iter()
        .map(|f| format!("{} {}", f.check, f.id))
        .collect()
}

// Verifies: VER-014
// Verifies: SCR-114.
// Verifies: DLV-001, BRC-002.
#[test]
fn each_faulty_sample_gives_exactly_its_finding() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
    let mut wrong = Vec::new();
    for number in 1..=25 {
        let sample = folder.join(format!("rc{number:02}"));
        let expect = std::fs::read_to_string(sample.join("expect.txt")).unwrap();
        let found = findings(&sample);
        if found != [expect.trim()] || !expect.starts_with(&format!("RC-{number:02} ")) {
            wrong.push((number, found));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
