// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the reader takes from a document, and what it refuses.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use kit_contract::{Approval, Caller};

use super::{Document, read};
use crate::map::Map;

const MAP: &str = "\
| Module | Prefix | Package | Purpose | May call | Step |
|---|---|---|---|---|---|
| [Notes](modules/notes.md) | `NOT` | `note` | Notes | — | 1 |
| [Movement](modules/movement.md) | `MOV` | `movement` | Money | notes, cards | 1 |
| [Cards](modules/cards.md) | `CRD` | `card` | Cards | notes (only `Get`) | 2 |
| [Risk](modules/risk.md) | `RSK` | `risk` | Risk | cards | 2 |
";

const FILE: &str = "\
## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `note.Write`, `Erase` | `customer`, `system` (`movement`, `cards`), `staff` | Keep a [note](x.md) | `approve+`, `none`, `four-eyes+reason` |
| `note.Get` | `customer`, `system` | Read | `session` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `note.written`, `note.erased` | Always | Note ID |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `note.maxPerDay` | 5 | 1 – 9 | bank | tighten |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `note.note.erase` | Erase | `note.Erase`, `other.Get` |
";

fn note(text: &str) -> Result<Document, String> {
    read("notes", "notes.md", text, &Map::read(MAP).unwrap())
}

// Verifies: DLV-004.
#[test]
fn operations_carry_callers_and_approvals() {
    let document = note(FILE).unwrap();
    assert_eq!(document.package, "note");
    let names: Vec<&str> = document
        .operations
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["Write", "Erase", "Get"]);
    let write = document.operations.first().unwrap();
    assert_eq!(write.purpose, "Keep a note");
    let [customer, system, staff] = write.access.as_slice() else {
        unreachable!("three callers");
    };
    assert_eq!(
        (customer.caller, customer.needs.as_slice()),
        (Caller::Customer, &[Approval::ApprovePlus][..])
    );
    assert_eq!(
        (system.caller, system.needs.as_slice()),
        (Caller::System, &[Approval::None][..])
    );
    assert_eq!(system.modules, ["cards", "movement"]);
    assert_eq!(staff.needs, [Approval::FourEyes, Approval::Reason]);
    let system = document.operations.last().unwrap().access.last().unwrap();
    assert_eq!(system.modules, ["movement", "cards", "notes"]);
}

// Verifies: DLV-004.
#[test]
fn a_shared_interface_does_not_stand_in_the_interface_of_the_module() {
    let row = "| `note.ListObligations`, `Close` | `system` | `ClosureParticipant` | `none` |\n";
    let after = "| `note.Get` | `customer`, `system` | Read | `session` |\n";
    let with = |row: &str| note(&FILE.replace(after, &format!("{after}{row}")));
    let operations = with(row).unwrap().operations;
    assert!(operations.iter().all(|o| !o.name.contains("Close")));
    assert_eq!(operations.len(), 3);
    for wrong in [
        row.replace("`none`", "`session`"),
        row.replace("`system`", "`system`, `staff`"),
    ] {
        let refused = with(&wrong).unwrap_err();
        assert!(refused.contains("ClosureParticipant"), "{refused}");
    }
    let other = with(&row.replace("`ClosureParticipant`", "Closes, see `ClosureParticipant`"));
    assert_eq!(other.unwrap().operations.len(), 5);
}

// Verifies: DLV-004.
#[test]
fn events_settings_permissions_and_callers_are_read() {
    let document = note(FILE).unwrap();
    let event = document.events.first().unwrap();
    assert_eq!(event.names, ["written", "erased"]);
    assert_eq!(event.content, "Note ID");
    let setting = document.settings.first().unwrap();
    assert_eq!(
        (setting.keys.as_slice(), setting.default.as_str()),
        (&["note.maxPerDay".to_owned()][..], "5")
    );
    let grant = document.permissions.first().unwrap();
    assert_eq!(grant.operations, ["note.Erase"]);
    let callers: Vec<(&str, Option<&str>)> = document
        .callers
        .iter()
        .map(|n| (n.module.as_str(), n.only.as_deref()))
        .collect();
    assert_eq!(callers, [("movement", None), ("cards", Some("only `Get`"))]);
}

// Verifies: DLV-004.
#[test]
fn what_cannot_be_read_for_certain_is_refused_with_its_line() {
    for (from, to, wanted) in [
        (
            "| `customer`, `system` | Read",
            "| `robot`, `system` | Read",
            "notes.md:6: unknown caller",
        ),
        (
            "| Read | `session` |",
            "| Read | `maybe` |",
            "notes.md:6: unknown approval maybe",
        ),
        (
            "| Read | `session` |",
            "| Read | `session`, `approve` |",
            "two approvals without words for the caller customer",
        ),
        (
            "| Read | `session` |",
            "| Read | `permission` |",
            "no approval for the caller customer",
        ),
        (
            "| Read | `session` |",
            "| Read |",
            "notes.md:6: a row needs 4 cells",
        ),
        ("| `note.Get` |", "| Get |", "notes.md:6: no operation"),
        ("| 5 | 1 – 9 |", "| 5 | |", "an incomplete setting"),
        (
            "| Operation | Caller |",
            "| Operation | Who |",
            "notes.md:3: the header must be \"Operation | Caller | Purpose | Approval\"",
        ),
        (
            "| Event | When | Content |",
            "| Event | When | What |",
            "notes.md:10: the header must be",
        ),
        (
            "| Permission | Allows |",
            "| Role | Allows |",
            "or \"Right | Allows | Operations\"",
        ),
        (
            "| Always | Note ID |",
            "| Always | |",
            "an incomplete event",
        ),
    ] {
        assert!(FILE.contains(from), "{from}");
        let fault = note(&FILE.replace(from, to)).unwrap_err();
        assert!(fault.contains(wanted), "{to}: {fault}");
    }
    assert!(
        read("unknown", "x.md", FILE, &Map::read(MAP).unwrap())
            .unwrap_err()
            .contains("no module unknown")
    );
}

// Verifies: DLV-004.
#[test]
fn the_files_of_ledger_and_wallets_are_read() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs");
    let map = std::fs::read_to_string(docs.join("module-map.md")).unwrap();
    let map = Map::read(&map).unwrap();
    for (module, operations, events) in [("ledger", 20, 9), ("wallets", 21, 12)] {
        let file = docs.join(format!("modules/{module}.md"));
        let text = std::fs::read_to_string(file).unwrap();
        let document = read(module, module, &text, &map).unwrap();
        assert_eq!(document.operations.len(), operations, "{module}");
        let named = document.events.iter().flat_map(|event| &event.names);
        assert_eq!(named.count(), events, "{module}");
        assert!(!document.settings.is_empty() && !document.permissions.is_empty());
    }
}

// Verifies: DLV-004, ARC-036.
#[test]
fn the_row_for_every_person_signed_in_is_read_and_held_to_its_names() {
    let text = |row: &str, approval: &str| {
        format!(
            "| Operation | Caller | Purpose | Approval |\n|---|---|---|---|\n\
             | `note.Own` | `staff` | Own work | `{approval}` |\n\n\
             | Permission | Allows | Operations |\n|---|---|---|\n{row}\n"
        )
    };
    let read = |row: &str, approval: &str| note(&text(row, approval));
    let every = "| Every person signed in | Own work | `note.Own` |";
    let document = read(every, "session").unwrap();
    assert!(document.permissions.is_empty());
    let own = document.operations.first().unwrap().access.first().unwrap();
    assert_eq!(own.needs, [Approval::Session]);
    let both = format!("{every}\n| `wallet.note.own` | Own | `note.Own` |");
    for (row, approval, wanted) in [
        (
            "| `wallet.note.own` | Own | `note.Own` |",
            "session",
            "no approval for the caller staff",
        ),
        (both.as_str(), "session", "has a permission and stands in"),
        (
            "| Every person signed in | Own work | `note.Own`, `note.Gone` |",
            "session",
            "which is no operation",
        ),
        (
            "| Every person signed in | Own work | `note.Own`, `other.Own` |",
            "session",
            "something that is no operation",
        ),
        (every, "permission", "no approval for the caller staff"),
    ] {
        let fault = read(row, approval).unwrap_err();
        assert!(fault.contains(wanted), "{row} {approval}: {fault}");
    }
}
