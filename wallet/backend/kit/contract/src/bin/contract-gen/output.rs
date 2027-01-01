// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reads files, and writes the generated ones or compares them with what is there.

use std::fs;
use std::path::Path;

use crate::Files;

/// Folders that hold generated files only; a file there that no module produces is left over.
const OWNED: [&str; 4] = [
    "backend/kit/declared/src",
    "registers/settings",
    "registers/rights",
    "registers/purposes",
];

pub(crate) fn load(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The names in a folder, sorted; none if the folder is missing.
pub(crate) fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The register of all modules together, which is left over when no module is left.
const SINGLE: &str = "registers/acts.json";

fn stale(root: &Path, files: &Files) -> Vec<String> {
    let mut found = Vec::new();
    if !files.contains_key(SINGLE) && root.join(SINGLE).exists() {
        found.push(SINGLE.to_owned());
    }
    for folder in OWNED {
        let paths = names(&root.join(folder))
            .into_iter()
            .map(|name| format!("{folder}/{name}"));
        found.extend(paths.filter(|path| !files.contains_key(path)));
    }
    found
}

/// Refuses if a generated file is missing, different or left over.
pub(crate) fn check(root: &Path, files: &Files) -> Result<(), String> {
    let mut wrong = stale(root, files);
    for (path, content) in files {
        if fs::read_to_string(root.join(path)).ok().as_ref() != Some(content) {
            wrong.push(path.clone());
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(format!(
        "out of date, run make wallet-registers: {}",
        wrong.join(", ")
    ))
}

/// Writes all files and removes the left over ones.
pub(crate) fn write(root: &Path, files: &Files) -> Result<(), String> {
    for path in stale(root, files) {
        fs::remove_file(root.join(&path)).map_err(|e| format!("{path}: {e}"))?;
    }
    for (path, content) in files {
        let target = root.join(path);
        let fault = |e: std::io::Error| format!("{path}: {e}");
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(fault)?;
        }
        fs::write(&target, content).map_err(fault)?;
    }
    Ok(())
}
