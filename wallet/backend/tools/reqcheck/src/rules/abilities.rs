// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `BRC-005`: a change of the registers of a part comes with a change of its row in the breach
//! analysis. A digest of both is stored.

use std::collections::BTreeMap;

use crate::checks::Finding;
use crate::tree::Tree;

const RULE: &str = "BRC-005";
const BREACH: &str = "wallet/docs/breach-analysis.md";
const REGISTERS: [&str; 3] = [
    "wallet/registers/parts/",
    "wallet/registers/calls/",
    "wallet/registers/rights/",
];

/// FNV-1a over the lines that say something.
fn digest<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let hash = lines
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .flat_map(|l| l.bytes().chain(*b"\n"))
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// The rows of the breach analysis for a register; every row of every table if the part
/// has none of its own, so that some row has to change.
fn row(breach: &str, register: &str) -> String {
    let file = register.rsplit('/').next().unwrap_or_default();
    let name = match file.split('.').next().unwrap_or_default() {
        "pin" => "PIN service",
        "staff-access" => "staff",
        "staff-configuration" => "configuration",
        other => other,
    };
    let marks = [format!("| `{name}` |"), format!("| {name} |")];
    let own = |l: &&str| marks.iter().any(|m| l.starts_with(m.as_str()));
    if breach.lines().any(|l| own(&l)) {
        digest(breach.lines().filter(own))
    } else {
        digest(breach.lines().filter(|l| l.starts_with('|')))
    }
}

/// For each register its digest and the digest of its row, as they are now.
#[must_use]
pub fn now(tree: &Tree) -> BTreeMap<String, (String, String)> {
    let breach = tree.files.get(BREACH).map_or("", String::as_str);
    let mut found = BTreeMap::new();
    for (path, text) in &tree.files {
        if REGISTERS.iter().any(|r| path.starts_with(r)) {
            found.insert(path.clone(), (digest(text.lines()), row(breach, path)));
        }
    }
    // Registers of a kind that the tree does not read are read here.
    let Some(root) = &tree.root else {
        return found;
    };
    for folder in REGISTERS {
        let entries = std::fs::read_dir(root.join(folder)).into_iter().flatten();
        for entry in entries.flatten() {
            let path = format!("{folder}{}", entry.file_name().to_string_lossy());
            // A register that cannot be read gets no digest and so differs from any stored.
            let text = tree.text(&path).unwrap_or_default();
            let said = (digest(text.lines()), row(breach, &path));
            found.insert(path, said);
        }
    }
    found
}

/// Every register that differs from what is stored.
#[must_use]
pub fn findings(
    now: &BTreeMap<String, (String, String)>,
    stored: &BTreeMap<String, (String, String)>,
) -> Vec<Finding> {
    let finding = |path: &str, reason: &str| Finding::new(RULE, path, 0, path, reason);
    let mut found: Vec<Finding> = stored
        .keys()
        .filter(|path| !now.contains_key(*path))
        .map(|path| finding(path, "the register is gone: remove its stored digest"))
        .collect();
    for (path, (register, row)) in now {
        match stored.get(path) {
            Some((r, b)) if r == register && b == row => {}
            Some((r, b)) if r != register && b == row => found.push(finding(
                path,
                "change the row of the part in the breach analysis, with the new worst case",
            )),
            _ => found.push(finding(path, "store the new digest")),
        }
    }
    found
}

/// What may be stored: new registers and changes that leave no register ahead of its row.
#[must_use]
pub fn accepted(
    now: &BTreeMap<String, (String, String)>,
    stored: &BTreeMap<String, (String, String)>,
) -> BTreeMap<String, (String, String)> {
    now.iter()
        .map(|(path, new)| {
            let ahead = stored
                .get(path)
                .filter(|old| old.0 != new.0 && old.1 == new.1);
            (path.clone(), ahead.unwrap_or(new).clone())
        })
        .collect()
}
