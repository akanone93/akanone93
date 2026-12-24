// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Makes the register of processing from the interface definitions and `register.tsv`
//! (CNS-070). The build fails and names every field marked personal that has no line, and every
//! line that no field stands behind (CNS-071).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

const DEFINITIONS: &str = "../../../proto/wallet/v1";

/// `OneName` as `one_name`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The name of the field that this line of a definition declares.
fn field(line: &str) -> Option<&str> {
    let (declared, number) = line.split_once('=')?;
    number
        .trim_start()
        .starts_with(|c: char| c.is_ascii_digit())
        .then(|| declared.split_whitespace().next_back())?
}

/// Every field marked personal of one definition, as `file.message.field`.
fn personal(path: &Path, found: &mut BTreeSet<String>) -> Result<(), Box<dyn Error>> {
    let file = path.file_stem().and_then(|s| s.to_str()).ok_or("name")?;
    let (mut message, mut marked) = (String::new(), false);
    for line in fs::read_to_string(path)?.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("message ") {
            message = snake(rest.split_whitespace().next().unwrap_or_default());
        }
        if line.starts_with("//") {
            marked |= line.contains("Type: personal");
        } else if !line.is_empty() {
            if let Some(name) = field(line).filter(|_| marked) {
                found.insert(format!("{file}.{message}.{name}"));
            }
            marked = false;
        }
    }
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "cargo names the output folder of a build script only in its environment"
)]
fn output() -> Result<PathBuf, Box<dyn Error>> {
    Ok(PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR")?))
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={DEFINITIONS}");
    println!("cargo::rerun-if-changed=register.tsv");
    let mut fields = BTreeSet::new();
    for entry in fs::read_dir(DEFINITIONS)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "proto") {
            personal(&path, &mut fields)?;
        }
    }
    let mut lines = BTreeMap::new();
    let text = fs::read_to_string("register.tsv")?;
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let mut columns = line.split('\t');
        let mut next = || columns.next().unwrap_or_default().to_owned();
        let source = next();
        let row = (next(), next(), next(), next());
        if row.0.is_empty() || row.1.is_empty() || row.2.is_empty() {
            return Err(format!("register.tsv: the line of {source} is not complete").into());
        }
        lines.insert(source, row);
    }
    let missing: Vec<&String> = fields.iter().filter(|f| !lines.contains_key(*f)).collect();
    let left: Vec<&String> = lines.keys().filter(|l| !fields.contains(*l)).collect();
    if !missing.is_empty() || !left.is_empty() {
        let found = format!("no register entry: {missing:?}; entry without field: {left:?}");
        return Err(found.into());
    }
    let mut out = String::from("&[\n");
    for (source, (category, purpose, basis, receivers)) in &lines {
        writeln!(
            out,
            "({source:?}, {category:?}, {purpose:?}, {basis:?}, {receivers:?}),"
        )?;
    }
    out.push_str("]\n");
    let target = output()?.join("register.rs");
    fs::write(target, out)?;
    Ok(())
}
