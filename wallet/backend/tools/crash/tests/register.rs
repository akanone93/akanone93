// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check over the sources of the wallet system (`VER-050`) and the list of what still lacks
//! its boundaries. The list may only get shorter.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests may stop"
)]

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use crash::{Missing, scan};

/// The calls on the list. It goes down with the list. It went up once, on 2026-12-25, when the
/// first tasks of the areas money and people came in, which are older than this check.
const LONGEST: usize = 64;
const LIST: &str = include_str!("../lacking.txt");

fn sources(folder: &Path, inside_src: bool, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if path.is_dir() {
            let skipped = [
                "target",
                "tests",
                "node_modules",
                "portal",
                "tools",
                "fakes",
                // The probe of the sandbox: it tries what a program must not do.
                "sample",
            ];
            if !skipped.contains(&name.as_str()) {
                sources(&path, inside_src || name == "src", out);
            }
        } else if inside_src && path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The calls without a boundary, by file and function.
fn lacking() -> BTreeMap<(String, String), Vec<Missing>> {
    let wallet = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files = Vec::new();
    sources(&wallet, false, &mut files);
    assert!(files.len() > 100, "the sources were not found");
    let mut found: BTreeMap<_, Vec<Missing>> = BTreeMap::new();
    for file in files {
        let short = file.strip_prefix(&wallet).unwrap().display().to_string();
        for missing in scan(&std::fs::read_to_string(&file).unwrap()).missing {
            let key = (short.clone(), missing.function.clone());
            found.entry(key).or_default().push(missing);
        }
    }
    found
}

fn listed() -> BTreeMap<(String, String), usize> {
    LIST.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            let key = (words[0].to_owned(), words[1].to_owned());
            (key, words[2].parse().unwrap())
        })
        .collect()
}

/// What is wrong between the sources and the list.
fn differences(
    found: &BTreeMap<(String, String), Vec<Missing>>,
    listed: &BTreeMap<(String, String), usize>,
) -> Vec<String> {
    let mut wrong = Vec::new();
    for (key, calls) in found {
        if calls.len() > listed.get(key).copied().unwrap_or(0) {
            for call in calls {
                wrong.push(format!(
                    "wallet/{}:{}: {} in {} without a step boundary before it",
                    key.0, call.line, call.form, key.1
                ));
            }
        }
    }
    for (key, count) in listed {
        let now = found.get(key).map_or(0, Vec::len);
        if now < *count {
            wrong.push(format!(
                "lacking.txt: shorten `{} {} {count}` to {now}",
                key.0, key.1
            ));
        }
    }
    wrong
}

// Verifies: VER-050.
#[test]
fn every_step_that_writes_or_sends_registers_a_boundary_or_is_on_the_list() {
    let (found, listed) = (lacking(), listed());
    let wrong = differences(&found, &listed);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let length: usize = listed.values().sum();
    assert_eq!(length, LONGEST, "the list may only get shorter");
}

// Verifies: VER-050. Example: VER-050/a.
#[test]
fn a_request_without_a_boundary_is_named_with_file_and_line() {
    let source = "impl A {\n    async fn pay(&self) {\n        \
                  self.boundaries.step_boundary(B);\n        net.send(one).await;\n        \
                  net.send(two).await;\n    }\n}\n";
    let scanned = scan(source);
    assert_eq!(scanned.boundaries, [3]);
    let [missing] = scanned.missing.as_slice() else {
        panic!("{:?}", scanned.missing)
    };
    assert_eq!((missing.line, missing.form), (5, ".send("));
    let found = BTreeMap::from([(("a.rs".to_owned(), "pay".to_owned()), vec![missing.clone()])]);
    let wrong = differences(&found, &BTreeMap::new());
    assert!(wrong[0].starts_with("wallet/a.rs:5:"), "{wrong:?}");
}

// Verifies: VER-050.
#[test]
fn a_boundary_in_a_macro_serves_one_call_of_it() {
    let one = "macro_rules! m { () => {{ b.step_boundary(X); net.send(x); }}; }\n";
    assert_eq!(scan(one).missing, []);
    let two = "macro_rules! m { () => {{ b.step_boundary(X); net.send(x); net.send(y); }}; }\n";
    assert_eq!(scan(two).missing.len(), 1);
}

// Verifies: VER-050.
#[test]
fn comments_texts_and_tests_are_not_read_and_a_boundary_serves_one_call() {
    let source = r##"
fn a<'x>(v: &'x [u8; 2]) {
    // net.send(x); fn b() {
    /* /* net.send(x) */ */
    let _ = ("net.send(", r#"net.send("{"#, '{', '\'', '"');
    b.step_boundary(X);
    ctx.transaction(c, |tx| {});
    ctx.transaction(c, |tx| {});
}
trait T { fn c(&self); }
#[cfg(test)]
mod tests { fn d() { net.send(x); b.step_boundary(X); } }
fn e() { let f = || net.send(x); }
"##;
    let scanned = scan(source);
    let at: Vec<(usize, &str)> = scanned
        .missing
        .iter()
        .map(|m| (m.line, m.function.as_str()))
        .collect();
    assert_eq!(at, [(8, "a"), (13, "e")]);
    assert_eq!(scanned.boundaries, [6]);
}

/// Writes the list anew; used when the list is shortened, never to lengthen it.
#[test]
#[ignore = "writes lacking.txt"]
#[expect(clippy::print_stdout, reason = "it says how long the list is")]
fn write_the_list() {
    let mut text = String::from(
        "# SPDX-FileCopyrightText: 2026 Plux contributors\n\
         # SPDX-License-Identifier: LicenseRef-Wallet-Proprietary\n\
         # Calls that write or send without a step boundary: file, function, number.\n\
         # The list may only get shorter (VER-050).\n",
    );
    let found = lacking();
    for ((file, function), calls) in &found {
        writeln!(text, "{file} {function} {}", calls.len()).unwrap();
    }
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("lacking.txt");
    std::fs::write(list, text).unwrap();
    println!("{}", found.values().map(Vec::len).sum::<usize>());
}
