// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! No interface holds a sentence that a program has written for a person (`ARC-058`): a text
//! field whose name promises words says in its comment whose words or which code it holds.
#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use std::path::Path;

/// Names under which a finished sentence would be put.
const PROSE: [&str; 13] = [
    "title",
    "description",
    "text",
    "label",
    "message",
    "sentence",
    "explanation",
    "warning",
    "advice",
    "hint",
    "summary",
    "note",
    "remark",
];

/// A code, words of a person, or an ID, which holds no words at all.
fn is_no_sentence(kind: &str) -> bool {
    matches!(kind, "code" | "personal" | "personal text")
        || (kind.len() == 4 && kind.ends_with('_'))
}

/// The string fields with such a name that are not marked as a code or a person's value.
fn unmarked(proto: &str) -> Vec<String> {
    let mut comment = String::new();
    let mut found = Vec::new();
    for line in proto.lines().map(str::trim) {
        if let Some(words) = line.strip_prefix("//") {
            comment.push_str(words);
            continue;
        }
        let mut words = line.split_whitespace();
        let mut first = words.next();
        if matches!(first, Some("optional" | "repeated")) {
            first = words.next();
        }
        let name = words.next().unwrap_or_default();
        let named = PROSE.contains(&name.strip_suffix('s').unwrap_or(name));
        let marked = comment
            .split_once("Type: ")
            .and_then(|(_, rest)| rest.split_once('.'))
            .is_some_and(|(kind, _)| is_no_sentence(kind));
        if first == Some("string") && named && !marked {
            found.push(name.to_owned());
        }
        comment.clear();
    }
    found
}

// Verifies: ARC-058. Example: ARC-058/a.
#[test]
fn no_interface_holds_a_sentence_for_a_person() {
    let bad = "// Shown to the customer.\n  string message = 1;\n  repeated string hints = 2;";
    assert_eq!(unmarked(bad), ["message", "hints"]);
    assert_eq!(unmarked("// Type: code.\n  string warning = 1;").len(), 0);
    for (kind, found) in [("nte_", 0), ("personal text", 0), ("text", 1), ("_", 1)] {
        let field = format!("// Note. Type: {kind}.\n  string note = 1;");
        assert_eq!(unmarked(&field).len(), found, "{kind}");
    }
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../proto/wallet/v1");
    let mut read = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let proto = std::fs::read_to_string(&path).unwrap();
        let found = unmarked(&proto);
        assert!(found.is_empty(), "{}: {found:?}", path.display());
        read += u32::from(!proto.is_empty());
    }
    assert!(read > 10, "{read}");
}
