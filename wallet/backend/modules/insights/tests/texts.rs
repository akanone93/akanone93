// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The texts of views, alerts and tips state facts and judge nobody.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

/// The keys of the texts that show what this module found.
const OWN: [&str; 3] = ["insights.", "title.insights.", "home.service-insights"];

fn read(file: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

/// Whether the text holds one of the words of its language.
fn judges(text: &str, language: &str, words: &[&str]) -> bool {
    let lower = text.to_lowercase();
    let apart: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let spaced = format!(" {} ", apart.join(" "));
    words.iter().any(|word| {
        if language == "ar" {
            spaced.contains(word)
        } else {
            spaced.contains(&format!(" {word} "))
        }
    })
}

// Verifies: INS-062.
#[test]
fn no_text_of_the_insights_judges_in_any_language() {
    let module = Path::new(env!("CARGO_MANIFEST_DIR"));
    let folder = module.join("../../../plugins/translations");
    let list = fs::read_to_string(module.join("judging.tsv")).unwrap();
    let mut words: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for line in list.lines().filter(|line| !line.starts_with('#')) {
        let (language, word) = line.split_once('\t').unwrap();
        words.entry(language).or_default().push(word);
    }
    let keys = read(&folder.join("keys.json"));
    let own: Vec<&str> = keys["keys"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| {
            OWN.iter()
                .any(|p| k["key"].as_str().unwrap().starts_with(p))
        })
        .map(|k| k["id"].as_str().unwrap())
        .collect();
    assert!(!own.is_empty(), "no texts found");
    let mut checked = 0;
    for entry in fs::read_dir(&folder).unwrap() {
        let file = entry.unwrap().path();
        if file.file_name().is_some_and(|name| name == "keys.json") {
            continue;
        }
        let texts = read(&file);
        let language = texts["locale"].as_str().unwrap();
        let language = language.split('-').next().unwrap();
        let listed = words.get(language);
        let listed = listed.unwrap_or_else(|| unreachable!("no judging words for {language}"));
        for id in &own {
            let text = texts["messages"][id].as_str().unwrap_or_default();
            assert!(!judges(text, language, listed), "{language}: {text}");
        }
        checked += 1;
    }
    assert!(checked >= 2);
    let en = &words["en"];
    assert!(judges("You spent too much on coffee.", "en", en));
    assert!(judges("Wasteful!", "en", en));
    assert!(!judges("Spent on coffee: 12.00", "en", en));
    assert!(judges("هذا تبذير", "ar", &words["ar"]));
}
