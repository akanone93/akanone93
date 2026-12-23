// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the reader takes from a document, and what it refuses.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use kit_contract::{Approval, Caller};

use super::{Document, read};

const MAP: &str = "\
| Module | Prefix | Package | Purpose | May call | Step |
|---|---|---|---|---|---|
| [Notes](modules/notes.md) | `NOT` | `note` | Notes | — | 1 |
| [Movement](modules/movement.md) | `MOV` | `movement` | Money | notes, ledger | 1 |
| [Cards](modules/cards.md) | `CRD` | `card` | Cards | notes (only `Get`) | 2 |
| [Risk](modules/risk.md) | `RSK` | `risk` | Risk | ledger | 2 |
";

const FILE: &str = "\
| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `note.Write`, `Erase` | `customer`, `system` (`movement`, `cards`), `staff` | Keep a [note](x.md) | `approve+`, `none`, `four-eyes+reason` |
| `note.Get` | `customer`, `system` (after a request) | Read | `session` |

| Event | When | Content |
|---|---|---|
| `note.written`, `note.erased` | Always | Note ID |

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `note.maxPerDay` | 5 | 1 – 9 | bank | tighten |

| Permission | Allows | Operations |
|---|---|---|
| `note.note.erase` | Erase | `note.Erase`, `other.Get` |
";

fn note(text: &str) -> Result<Document, String> {
    read("notes", "notes.md", text, MAP)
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
    assert_eq!(system.only, ["movement", "cards"]);
    assert_eq!(staff.needs, [Approval::FourEyes, Approval::Reason]);
    let get = document.operations.last().unwrap();
    let system = get.access.last().unwrap();
    assert_eq!(system.condition.as_deref(), Some("after a request"));
    assert_eq!(system.only, Vec::<String>::new());
}

// Verifies: DLV-004.
#[test]
fn events_settings_permissions_and_callers_are_read() {
    let document = note(FILE).unwrap();
    assert_eq!(document.events, ["written", "erased"]);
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
            "| `customer`, `system` (after",
            "| `robot`, `system` (after",
            "notes.md:4: unknown caller",
        ),
        (
            "| Read | `session` |",
            "| Read | `maybe` |",
            "notes.md:4: unknown approval maybe",
        ),
        (
            "| Read | `session` |",
            "| Read | `session`, `approve` |",
            "several approvals",
        ),
        (
            "| Read | `session` |",
            "| Read | `permission` |",
            "no approval for the caller customer",
        ),
        (
            "| Read | `session` |",
            "| Read |",
            "notes.md:4: a row needs 4 cells",
        ),
        ("| `note.Get` |", "| Get |", "notes.md:4: no operation"),
        ("| 5 | 1 – 9 |", "| 5 | |", "an incomplete setting"),
        (
            "| Operation | Caller |",
            "| Operation | Who |",
            "no table of operations",
        ),
    ] {
        assert!(FILE.contains(from), "{from}");
        let fault = note(&FILE.replace(from, to)).unwrap_err();
        assert!(fault.contains(wanted), "{to}: {fault}");
    }
    assert!(
        read("unknown", "x.md", FILE, MAP)
            .unwrap_err()
            .contains("no package")
    );
}

// Verifies: DLV-004.
#[test]
fn the_files_of_ledger_and_wallets_are_read() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs");
    let map = std::fs::read_to_string(docs.join("module-map.md")).unwrap();
    for (module, operations, events) in [("ledger", 20, 8), ("wallets", 23, 12)] {
        let file = docs.join(format!("modules/{module}.md"));
        let text = std::fs::read_to_string(file).unwrap();
        let document = read(module, module, &text, &map).unwrap();
        assert_eq!(document.operations.len(), operations, "{module}");
        assert_eq!(document.events.len(), events, "{module}");
        assert!(!document.settings.is_empty() && !document.permissions.is_empty());
    }
}
