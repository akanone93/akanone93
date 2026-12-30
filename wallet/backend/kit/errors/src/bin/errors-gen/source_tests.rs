// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Refusals of the reader.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;

const TABLE: &str = "| Code | Reason | When | Customer sees |\n|---|---|---|---|\n";

fn source(module: &str, rows: &str) -> (String, String, String) {
    let file = format!("{module}.md");
    (module.to_owned(), file, format!("{TABLE}{rows}"))
}

fn map(names: &[(&str, u16, u16)]) -> BTreeMap<String, (u16, u16)> {
    names
        .iter()
        .map(|(n, l, h)| ((*n).to_owned(), (*l, *h)))
        .collect()
}

fn refusal(sources: &[(String, String, String)]) -> String {
    let ranges = map(&[("a", 1, 9), ("b", 10, 19)]);
    assemble(&ranges, sources).unwrap_err()
}

const B: &str = "| `WLT-0010` | `X` | w | t |\n";

// Verifies: ARC-060.
#[test]
fn unreadable_rows_are_refused_with_file_and_line() {
    for bad in [
        "| WLT-0001 | `X` | w | t |\n",
        "| `WLT-001` | `X` | w | t |\n",
        "| `WLT-0001` | x | w | t |\n",
        "| `WLT-0001` | `X` | w |\n",
        "| `WLT-0001` | `X` | w | t\n",
    ] {
        let fault = refusal(&[source("a", bad), source("b", B)]);
        assert!(fault.starts_with("a.md:3: "), "{fault}");
    }
}

// Verifies: ARC-060.
#[test]
fn a_row_without_its_first_bar_is_refused() {
    let good = "| `WLT-0001` | `X` | w | t |\n";
    for lost in ["`WLT-0002` | `Y` | w | t |\n", "WLT-0002 | `Y` | w | t\n"] {
        for after in ["", good] {
            let fault = refusal(&[source("a", &format!("{good}{lost}{after}")), source("b", B)]);
            assert!(fault.starts_with("a.md:4: "), "{fault}");
        }
    }
    let stray = (
        "a".to_owned(),
        "a.md".to_owned(),
        "`WLT-0001` | x |\n".to_owned(),
    );
    assert_eq!(refusal(&[stray]), "a.md:1: a code outside an error table");
}

// Verifies: ARC-060.
#[test]
fn missing_text_is_refused() {
    for bad in [
        "| `WLT-0001` | `X` |  | t |\n",
        "| `WLT-0001` | `X` | w |  |\n",
    ] {
        let fault = refusal(&[source("a", bad), source("b", B)]);
        assert_eq!(fault, "a.md:3: missing text");
    }
}

// Verifies: ARC-060.
#[test]
fn double_codes_reasons_and_foreign_ranges_are_refused() {
    let twice = "| `WLT-0001` | `X` | w | t |\n| `WLT-0001` | `Y` | w | t |\n";
    let fault = refusal(&[source("a", twice), source("b", B)]);
    assert!(fault.starts_with("a.md:4: WLT-0001 is already used at a.md:3"));
    let same = "| `WLT-0001` | `X` | w | t |\n| `WLT-0002` | `X` | w | t |\n";
    let fault = refusal(&[source("a", same), source("b", B)]);
    assert_eq!(fault, "a.md:4: reason X is used twice");
    let fault = refusal(&[source("a", B), source("b", B)]);
    assert_eq!(fault, "a.md:3: WLT-0010 is outside the module's range");
}

// Verifies: ARC-060.
#[test]
fn codes_outside_tables_and_unmatched_modules_are_refused() {
    let stray = (
        "a".to_owned(),
        "a.md".to_owned(),
        "| `WLT-0001` | x |\n".to_owned(),
    );
    assert_eq!(refusal(&[stray]), "a.md:1: a code outside an error table");
    let fault = refusal(&[source("c", B)]);
    assert_eq!(fault, "c.md:1: no range in the module map");
    assert_eq!(refusal(&[source("b", "")]), "b.md:1: no error table");
    assert!(refusal(&[source("b", B)]).contains("no document for a"));
}

// Verifies: ARC-060.
#[test]
fn a_dash_means_no_customer_text_and_links_lose_their_path() {
    let text = format!("{TABLE}| `WLT-0001` | `X` | [r](../a.md) §5 | — (staff) |\n");
    let found = rows("a.md", &text).unwrap();
    let row = &found.first().unwrap().1;
    assert_eq!(row.when, "r §5");
    assert_eq!(
        (row.customer.as_deref(), row.note.as_deref()),
        (None, Some("(staff)"))
    );
}

// Verifies: ARC-060.
#[test]
fn ranges_come_from_the_module_map() {
    let text =
        "| [a](modules/a.md) | `A` | 1000–1049 |\nGeneral errors use `WLT-0001` to `WLT-0099`.\n";
    let found = ranges(text).unwrap();
    assert_eq!(found, map(&[("a", 1000, 1049), ("general", 1, 99)]));
    let double = "| [a](modules/a.md) | 1–2 |\n| [a](modules/a.md) | 3–4 |\n";
    assert!(
        ranges(double)
            .unwrap_err()
            .starts_with("docs/module-map.md:2:")
    );
}
