// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Refusals of the lists.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;
use crate::source::assemble;

fn register() -> Vec<Module> {
    let table = "| Code | Reason | When | Customer sees |\n|---|---|---|---|\n\
        | `WLT-0001` | `LIMIT` | w | The largest amount |\n\
        | `WLT-0002` | `FORGED` | w | — (alarm) |\n\
        | `WLT-0003` | `LOST` | w | Not known yet |\n\
        | `WLT-0004` | `BLOCKED` | w | Blocked, with contact |\n";
    let ranges = [("a".to_owned(), (1, 9))].into();
    let source = ("a".to_owned(), "a.md".to_owned(), table.to_owned());
    assemble(&ranges, &[source]).unwrap()
}

fn row(register: &[Module], place: usize) -> &Row {
    register.first().unwrap().errors.get(place).unwrap()
}

// Verifies: ARC-064.
#[test]
fn an_alarm_or_an_unknown_outcome_carries_no_value() {
    let mut register = register();
    apply(&mut register, UNKNOWN, "WLT-0003 LOST\n").unwrap();
    assert!(row(&register, 1).alarm && row(&register, 2).unknown);
    for line in ["WLT-0002 FORGED check:field", "WLT-0003 LOST left:count"] {
        let fault = apply(&mut register, VALUES, line).unwrap_err();
        assert!(
            fault.ends_with("this code must not carry a value"),
            "{fault}"
        );
    }
}

// Verifies: ARC-060, ARC-064.
#[test]
fn values_come_only_from_readable_lines() {
    for (rest, reason) in [
        ("", "one to three values"),
        ("a:count b:count c:count d:count", "one to three values"),
        ("largest", "`name:type`"),
        ("Largest:amount", "small letters"),
        (":amount", "small letters"),
        ("largest:text", "the type is not"),
        ("largest:amount largest:count", "used twice"),
    ] {
        let line = format!("# note\n\nWLT-0001 LIMIT {rest}");
        let fault = apply(&mut register(), VALUES, &line).unwrap_err();
        assert!(fault.starts_with("values.txt:3: WLT-0001: "), "{fault}");
        assert!(fault.contains(reason), "{fault}");
    }
    let mut register = register();
    let lines = "WLT-0001 LIMIT largest:amount until:instant\n";
    apply(&mut register, VALUES, lines).unwrap();
    let kinds: Vec<Kind> = row(&register, 0).values.iter().map(|v| v.kind).collect();
    assert_eq!(kinds, [Kind::Amount, Kind::Instant]);
}

// Verifies: ARC-060.
#[test]
fn lines_that_do_not_fit_the_register_are_refused() {
    for (line, reason) in [
        ("WLT-0009 LIMIT", "no such code"),
        ("WLT-0001 OTHER", "no such code"),
        ("WLT-0001", "code and reason"),
        ("WLT-0001 LIMIT more", "nothing may follow"),
        ("WLT-0002 FORGED", "no text for this code"),
        ("WLT-0001 LIMIT\nWLT-0001 LIMIT", "a second line"),
    ] {
        let fault = apply(&mut register(), DESCRIPTIONS, line).unwrap_err();
        assert!(fault.contains(reason), "{fault}");
    }
}

// Verifies: ARC-061.
#[test]
fn a_description_is_no_text_for_a_person() {
    let mut register = register();
    assert_eq!(row(&register, 0).fallback(), Some("The largest amount"));
    let fault = check_descriptions(&register).unwrap_err();
    assert!(fault.starts_with("WLT-0004: the cell describes"), "{fault}");
    apply(
        &mut register,
        DESCRIPTIONS,
        "WLT-0001 LIMIT\nWLT-0004 BLOCKED\n",
    )
    .unwrap();
    check_descriptions(&register).unwrap();
    assert_eq!(row(&register, 0).fallback(), None);
    assert_eq!(row(&register, 2).fallback(), Some("Not known yet"));
}
