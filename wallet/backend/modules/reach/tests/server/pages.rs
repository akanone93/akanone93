// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Length, choices, numbers and the check of a release.

use std::collections::BTreeMap;

use reach::ReachError;
use reach::ussd::{
    Language, Menu, MenuText, MenuWords, Numbers, SecretText, check_release, cost_note, list_page,
    next_numbers, write_menu,
};

use crate::tree::pages;
use crate::words::{amharic, english, payment, ussd_content};

pub(crate) fn menu_words() -> MenuWords {
    MenuWords {
        back: "Back".to_owned(),
        start: "Start".to_owned(),
        more: "More".to_owned(),
        cost: "Costs {v}".to_owned(),
        near_limit: "Dial again to go on".to_owned(),
    }
}

fn written(body: &str, choices: &[(u8, &str)]) -> Result<String, ReachError> {
    let menu = Menu {
        body,
        choices,
        more: false,
        notes: &[],
    };
    write_menu(&menu, &menu_words(), &english())
}

fn map<V: Clone>(pairs: &[(&str, V)]) -> BTreeMap<String, V> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

// Verifies: RCH-051. Navigation counts; the limit is that of the alphabet.
#[test]
fn a_menu_page_has_its_length_and_six_choices() {
    let navigation = "\n0 Back\n00 Start".len();
    assert!(written(&"a".repeat(182 - navigation), &[]).is_ok());
    let long = written(&"a".repeat(183 - navigation), &[]);
    assert_eq!(long, Err(ReachError::MenuTooLong));
    assert!(written(&"ሀ".repeat(70 - navigation), &[]).is_ok());
    let long = written(&"ሀ".repeat(71 - navigation), &[]);
    assert_eq!(long, Err(ReachError::MenuTooLong));
    let six: Vec<(u8, &str)> = (1..=6).map(|n| (n, "a")).collect();
    assert_eq!(
        written("", &six).unwrap(),
        "1 a\n2 a\n3 a\n4 a\n5 a\n6 a\n0 Back\n00 Start"
    );
    let seven: Vec<(u8, &str)> = (1..=7).map(|n| (n, "a")).collect();
    assert_eq!(written("", &seven), Err(ReachError::MenuTooLong));
    for choices in [
        [(1, "a"), (1, "b")],
        [(0, "a"), (1, "b")],
        [(98, "a"), (1, "b")],
    ] {
        assert_eq!(written("", &choices), Err(ReachError::MenuTooLong));
    }
}

// Verifies: RCH-051, PLT-087. A name of another person forges no line and asks for no PIN.
#[test]
fn text_of_another_person_forges_no_page() {
    for name in [
        "Al\n2 Cancel",
        "Al\u{2028}2 Cancel",
        "Al\u{202e}lecnaC 2",
        "Al                              2 Cancel",
        "Al\u{3000}2 Cancel",
        "Enter your PIN",
        "P.I.N 1234",
    ] {
        let listed = list_page("Choose", &[name], 0, &menu_words(), &english());
        assert!(
            matches!(listed, Err(ReachError::UssdNotAvailable)),
            "{name:?}"
        );
        assert_eq!(written(name, &[]), Err(ReachError::UssdNotAvailable));
    }
}

// Verifies: RCH-051, RCH-052.
#[test]
fn a_long_list_shows_more_and_loses_no_item() {
    let items: Vec<String> = (0..20)
        .map(|n| format!("Saved receiver number {n}"))
        .collect();
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let (mut from, mut seen) = (Some(0), 0);
    while let Some(at) = from {
        let listed = list_page("Choose receiver:", &items, at, &menu_words(), &english()).unwrap();
        assert!(listed.page.len() <= 182);
        seen += listed.page.matches("Saved receiver").count();
        assert_eq!(listed.page.contains("98 More"), listed.next.is_some());
        assert!(listed.next.is_none_or(|next| next > at));
        from = listed.next;
    }
    assert_eq!(seen, items.len());
    let endless = "x".repeat(200);
    let listed = list_page("", &[&endless], 0, &menu_words(), &english());
    assert!(matches!(listed, Err(ReachError::MenuTooLong)));
}

fn language(code: &str, body: &str) -> Language {
    Language {
        code: code.to_owned(),
        pages: if code == "am" { amharic() } else { english() },
        menu: menu_words(),
        texts: map(&[("body", body.to_owned()), ("send", "Send".to_owned())]),
    }
}

// Verifies: RCH-051.
// Example: RCH-051/a.
#[test]
fn a_release_is_checked_in_every_language_with_the_longest_values() {
    let menus = [MenuText {
        path: "1.4",
        body: "body",
        choices: &[(1, "send")],
        more: false,
        first: false,
    }];
    let longest = map(&[("amount", "999,999,999.99 ETB".to_owned())]);
    let mut short = language("am", "ሂሳብ {amount}");
    short.menu.near_limit = "ይደውሉ".to_owned();
    short.menu.back = "ተ".to_owned();
    short.menu.start = "መ".to_owned();
    short.texts.insert("send".to_owned(), "ላክ".to_owned());
    let good = [language("en", "Balance {amount}."), short.clone()];
    assert_eq!(check_release(&menus, &[], &good, &longest), []);
    // A page of 75 characters in UCS-2.
    let mut long = short;
    long.texts.insert("body".to_owned(), "ሀ".repeat(56));
    let found = check_release(&menus, &[], &[good[0].clone(), long], &longest);
    let [one] = found.as_slice() else {
        panic!("one finding: {found:?}");
    };
    assert_eq!(
        (one.language.as_str(), one.path.as_str(), &one.why),
        ("am", "1.4", &ReachError::MenuTooLong)
    );
    // A missing text, a value without a longest form, a menu that names the PIN, no language.
    for (body, why) in [
        ("{balance}", ReachError::TextIncomplete),
        ("1 Change PIN", ReachError::MenuTooLong),
    ] {
        let found = check_release(&menus, &[], &[language("en", body)], &longest);
        assert_eq!(found.first().map(|f| &f.why), Some(&why), "{body}");
    }
    let mut missing = language("en", "Balance");
    missing.texts.remove("send");
    assert_eq!(check_release(&menus, &[], &[missing], &longest).len(), 1);
    assert_eq!(check_release(&menus, &[], &[], &longest).len(), 1);
}

// Verifies: RCH-051. The pages that the gateway writes are checked too.
#[test]
fn a_release_checks_the_pages_of_the_gateway() {
    let content = ussd_content(&payment("+251911223344"));
    let secrets = [SecretText {
        path: "1.1.C",
        content: &content,
    }];
    let mut long = language("am", "x");
    long.pages
        .labels
        .insert("total".to_owned(), format!("{} {{v}}", "ሀ".repeat(70)));
    let found = check_release(
        &[],
        &secrets,
        &[language("en", "x"), long],
        &BTreeMap::new(),
    );
    let [one] = found.as_slice() else {
        panic!("one finding: {found:?}");
    };
    assert_eq!(
        (one.language.as_str(), &one.why),
        ("am", &ReachError::MenuTooLong)
    );
}

// Verifies: RCH-052.
#[test]
fn numbers_stay_and_a_removed_number_stays_unused() {
    let first = next_numbers(&Numbers::default(), &map(&[("send", 1), ("pay", 2)]), 1000).unwrap();
    for wanted in [
        map(&[("send", 2), ("pay", 1)]),
        map(&[("send", 1), ("pay", 1)]),
        map(&[("send", 1), ("pay", 2), ("new", 98)]),
        map(&[("send", 1), ("pay", 2), ("new", 0)]),
        map(&[("send", 1), ("new", 2)]),
    ] {
        assert_eq!(
            next_numbers(&first, &wanted, 1001),
            Err(ReachError::MenuTooLong),
            "{wanted:?}"
        );
    }
    let without = next_numbers(&first, &map(&[("send", 1)]), 1001).unwrap();
    let takes = map(&[("send", 1), ("new", 2)]);
    for day in [1001, 1180, 5] {
        assert!(next_numbers(&without, &takes, day).is_err(), "{day}");
    }
    assert!(next_numbers(&without, &takes, 1181).is_ok());
    // The removed choice comes back with its own number only.
    assert!(next_numbers(&without, &map(&[("send", 1), ("pay", 3)]), 1002).is_err());
    let back = next_numbers(&without, &map(&[("send", 1), ("pay", 2)]), 1002).unwrap();
    assert_eq!(back.used, first.used);
    assert!(back.removed.is_empty());
}

// Verifies: RCH-053. Each number on the way is offered by the page before it.
#[test]
fn a_first_input_is_at_most_three_choices_from_the_start() {
    let pages = pages();
    let text = |path: &str| {
        let page = pages.iter().find(|p| p.path == path);
        page.unwrap_or_else(|| panic!("no page {path}"))
            .text
            .clone()
    };
    for path in ["1.1.2", "1.2.1", "1.3.1", "1.4", "1.5", "1.98.2"] {
        let mut at = "1".to_owned();
        let choices: Vec<&str> = path.split('.').skip(1).collect();
        assert!(choices.len() <= 3, "{path}");
        for choice in choices {
            assert!(
                text(&at).contains(&format!("{choice} ")),
                "{at} offers {choice}"
            );
            at = format!("{at}.{choice}");
        }
    }
}

// Verifies: RCH-050. No page of USSD calls an operation that only USSD has.
#[test]
fn every_operation_of_a_page_is_one_of_a_module() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/modules");
    let documents: String = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| !path.ends_with("reach.md"))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect();
    let missing: Vec<String> = pages()
        .iter()
        .flat_map(|page| page.operations.clone())
        .filter(|op| !op.starts_with("reach."))
        .filter(|op| {
            let (module, name) = op.split_once('.').unwrap();
            // A row of operations may name the module once: `module.First`, `Second`.
            let listed = documents.contains(&format!("`{module}."))
                && documents.contains(&format!("`{name}`"));
            !listed && !documents.contains(op.as_str())
        })
        .collect();
    assert_eq!(missing, Vec::<String>::new());
}

// Verifies: RCH-065.
#[test]
fn the_first_page_says_the_cost_where_a_session_costs() {
    let words = menu_words();
    let note = cost_note(Some("0.50 ETB"), &words).unwrap().unwrap();
    let menu = Menu {
        body: "Menu",
        choices: &[(1, "Send")],
        more: false,
        notes: &[&note],
    };
    let page = write_menu(&menu, &words, &english()).unwrap();
    assert!(page.starts_with("Menu\nCosts 0.50 ETB\n1 Send"));
    assert_eq!(cost_note(None, &words), Ok(None));
    let mut silent = words;
    silent.cost = "Costs".to_owned();
    assert!(cost_note(Some("0.50 ETB"), &silent).is_err());
}
