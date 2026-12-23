// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading and writing the files in `vectors/`.

use std::path::PathBuf;

use proofs::{Object, Refusal, Value, Word as _};

use super::TestKey;

/// A file of the vectors.
pub fn vectors(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("vectors")
        .join(name)
}

/// A line of a file of the vectors.
pub fn row(members: &[(&str, &str)]) -> Object {
    let mut row = Object::new();
    for (name, value) in members {
        row.put(name, Value::Text((*value).to_owned())).unwrap();
    }
    row
}

pub fn key_row(key: &TestKey) -> Object {
    row(&[
        ("alg", &key.alg.write()),
        ("kid", key.kid),
        ("test_only_private_hex", key.private),
        ("public_hex", key.public),
        ("use", "tests only: a published key that protects nothing"),
    ])
}

pub fn write(name: &str, rows: &[Object]) {
    let rows: Vec<String> = rows.iter().map(Object::write).collect();
    std::fs::write(vectors(name), format!("[\n{}\n]\n", rows.join(",\n"))).unwrap();
}

pub fn read(name: &str) -> Vec<Object> {
    let text = std::fs::read_to_string(vectors(name)).unwrap();
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !matches!(*line, "[" | "]"))
        .collect();
    assert!(!lines.is_empty(), "{name} is empty");
    let object = |line: &&str| {
        Object::read(line.trim_end_matches(',').as_bytes(), 64 * 1024).expect("a canonical line")
    };
    lines.iter().map(object).collect()
}

/// Takes a member that must be there.
pub fn text(row: &mut Object, name: &str) -> String {
    optional(row, name).unwrap_or_else(|| panic!("{name} is missing"))
}

/// Takes a member that may be missing.
pub fn optional(row: &mut Object, name: &str) -> Option<String> {
    match row.take(name) {
        Some(Value::Text(text)) => Some(text),
        Some(Value::List(_)) => panic!("{name} is a list"),
        None => None,
    }
}

/// A statement as a member: its parts, so that no tool takes it for a real token.
pub fn parts(statement: &str) -> Value {
    Value::List(statement.split('.').map(str::to_owned).collect())
}

/// Takes a statement that [`parts`] has written.
pub fn joined(row: &mut Object, name: &str) -> Option<String> {
    match row.take(name) {
        Some(Value::List(parts)) => Some(parts.join(".")),
        _ => None,
    }
}

pub fn hex(bytes: &[u8]) -> String {
    let digits: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    digits.concat()
}

pub fn outcome(refusal: Option<Refusal>) -> String {
    refusal.map_or_else(|| "ok".to_owned(), |refusal| refusal.write())
}
