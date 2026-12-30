// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the generated files, or compares them with what is there.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Folders that hold generated files only, with the extension of those files.
const OWNED: [(&str, &str); 3] = [
    ("errors", "json"),
    ("errors/gen", ""),
    ("backend/kit/errors/src/codes", "rs"),
];

/// Files in the generated folders that the register no longer produces.
fn stale(root: &Path, files: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for (folder, extension) in OWNED {
        let Ok(entries) = fs::read_dir(root.join(folder)) else {
            continue;
        };
        for entry in entries {
            let entry = entry.map_err(|e| format!("{folder}: {e}"))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{folder}/{name}");
            let matches = extension.is_empty()
                || Path::new(&name).extension().is_some_and(|x| x == extension);
            if entry.path().is_file() && matches && !files.contains_key(&path) {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// Refuses if any generated file is missing, different or left over.
pub(crate) fn check(root: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    let mut wrong = stale(root, files)?;
    for (path, content) in files {
        if fs::read_to_string(root.join(path)).ok().as_ref() != Some(content) {
            wrong.push(path.clone());
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    let list = wrong.join(", ");
    Err(format!("out of date, run make wallet-errors-gen: {list}"))
}

/// Writes all files and removes the left over ones.
pub(crate) fn write(root: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    for path in stale(root, files)? {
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
