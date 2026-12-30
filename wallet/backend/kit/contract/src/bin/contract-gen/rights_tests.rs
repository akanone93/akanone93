// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use super::*;

const TABLE: &str = "| Right | Allows | Operations |\n|---|---|---|\n\
    | `company.view` | See | `note.List`, `Get`, `mail.List` |\n\
    | `company.write` | Write | `mail.Send` |\n";

const KNOWN: [&str; 5] = [
    "note.List",
    "note.Get",
    "mail.List",
    "mail.Send",
    "mail.Get",
];

fn known() -> BTreeSet<&'static str> {
    KNOWN.into_iter().collect()
}

// Verifies: BUS-019 (C), MER-016 (C).
#[test]
fn a_name_belongs_to_the_package_before_it() {
    let rights = read("note", "d.md", TABLE, &known()).unwrap();
    let opened: Vec<_> = rights
        .iter()
        .map(|r| (r.name.as_str(), r.operations.join(" ")))
        .collect();
    assert_eq!(
        opened,
        [
            ("company.view", "note.List note.Get mail.List".to_owned()),
            ("company.write", "mail.Send".to_owned()),
        ]
    );
}

// Verifies: BUS-019 (C).
#[test]
fn a_name_that_no_module_has_is_refused_with_its_line() {
    for wrong in [
        "`note.Lst`",
        "`note.List`, `Send`",
        "`note.List now`",
        "`note.`",
    ] {
        let table = TABLE.replace("`mail.Send`", wrong);
        let fault = read("note", "d.md", &table, &known()).unwrap_err();
        assert!(fault.starts_with("d.md:4: "), "{fault}");
    }
}
