// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

#![allow(clippy::unwrap_used)]

use super::*;

const HEAD: &str = "| Action | Operation | Prepares | Approves | Class | Message |\n\
    |---|---|---|---|---|---|\n";

fn read(rows: &str) -> Result<Signing, String> {
    Signing::read(&format!("{HEAD}{rows}"))
}

// Verifies: STF-033 (C), STF-062 (C).
#[test]
fn an_operation_has_the_lowest_and_the_highest_class_of_two_persons() {
    let signing = read(
        "| a | `note.Decide` | x | y | `S1`, `S2` | |\n\
         | b | `note.Decide` | x | y | `S3` | |\n\
         | c | `note.Put`, `note.Turn` | x | y | `S2`; `S4` outside | |\n\
         | d | `note.Stop` | x | — | `S0` | |\n\
         | e | registration | x | y | `S4` | |\n",
    )
    .unwrap();
    let all: Vec<_> = signing.classes.iter().collect();
    let found = |name: &str| signing.classes.get(name).copied();
    assert_eq!(all.len(), 3, "{all:?}");
    assert_eq!(found("note.Decide"), Some((2, 3)));
    assert_eq!(found("note.Put"), Some((2, 4)));
    assert_eq!(found("note.Turn"), Some((2, 4)));
    assert!(read("| a | `note.Decide` | x | y | none | |\n").is_err());
}

// Verifies: STF-027 (C).
#[test]
fn only_a_clause_that_signs_gives_the_right_to_sign() {
    let text = "`note.List`, `Get`; signs `note.Decide`, `Put`; `note.Turn`";
    assert_eq!(signed("x", text), ["note.Decide", "note.Put"]);
    let text = "Signs `Put`; signs `config.Submit` and `config.Activate` for the kinds `fees`";
    let found = signed("note", text);
    assert_eq!(found, ["note.Put", "config.Submit", "config.Activate"]);
    let none = signed("note", "`note.SignList`");
    assert!(none.is_empty(), "{none:?}");
}

// Verifies: STF-027 (C).
#[test]
fn a_class_or_a_signature_of_an_unknown_operation_is_refused() {
    let mut files = Files::new();
    let mut signing = read("| a | `note.Decide` | x | y | `S2` | |\n").unwrap();
    assert!(signing.render(&mut files).is_err());
    for name in ["note.Decide", "note.End"] {
        signing.known.insert(name.to_owned());
        signing.two.insert(name.to_owned());
    }
    signing.render(&mut files).unwrap();
    let text = files.values().next().unwrap();
    assert!(text.contains("(\"note.Decide\", 2, 2, &[]),\n    (\"note.End\", 2, 2, &[]),"));
    let one = BTreeSet::from(["wallet.note.approve".to_owned()]);
    signing.signs.insert("note.List".to_owned(), one);
    assert!(signing.render(&mut files).is_err());
}

// Verifies: STF-031 (C), STF-062 (C).
#[test]
fn what_one_person_signs_and_what_only_stops_have_lists_of_their_own() {
    let mut signing = read(
        "| a | `note.Turn` | x | — | `S0` | |\n\
         | b | `note.Turn` | x | y | `S2` | |\n\
         | c | `note.Send` | x | — | `S1` | |\n\
         | d | `note.Decide` | x | y | `S1`, `S2` | |\n",
    )
    .unwrap();
    for name in ["note.Turn", "note.Send"] {
        signing.known.insert(name.to_owned());
    }
    // A name that no interface has is refused in every list.
    assert!(signing.render(&mut Files::new()).is_err());
    signing.known.insert("note.Decide".to_owned());
    let members = vec!["checks.*.passed".to_owned(), "on".to_owned()];
    signing.plain.insert("note.Turn".to_owned(), members);
    let mut files = Files::new();
    signing.render(&mut files).unwrap();
    let text = files.values().next().unwrap();
    let after = |name: &str| text.split_once(name).unwrap().1.split_once("];").unwrap().0;
    let listed = |name: &str| -> Vec<String> {
        let all = after(name).lines().filter(|line| line.contains("note."));
        all.map(|line| line.trim().to_owned()).collect()
    };
    assert_eq!(
        listed("SIGNING_ALONE"),
        ["\"note.Decide\",", "\"note.Send\","]
    );
    assert_eq!(listed("STOPPING"), ["\"note.Turn\","]);
    assert_eq!(
        listed("PLAIN_MEMBERS"),
        ["(\"note.Turn\", &[\"checks.*.passed\", \"on\"]),"]
    );
    assert!(after("SIGNING:").contains("(\"note.Turn\", 2, 2, &[])"));
    signing.stops.insert("note.Lost".to_owned());
    assert!(signing.render(&mut Files::new()).is_err());
}
