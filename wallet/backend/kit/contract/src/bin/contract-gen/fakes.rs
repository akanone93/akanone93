// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Refuses a fake as an ordinary dependency (`DLV-007`).

use std::fs;
use std::path::Path;

/// Folders of a workspace that are not searched.
const SKIPPED: [&str; 3] = ["target", "node_modules", ".git"];

/// Whether a table of a manifest names what a program is built from. The table of the whole
/// workspace counts too, because it could give a fake another name.
fn is_built_from(header: &str) -> bool {
    let mut names = header.trim_matches(['[', ']']).split('.').map(str::trim);
    names.any(|name| ["dependencies", "build-dependencies"].contains(&name))
}

fn names_a_fake(line: &str) -> bool {
    let inside = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    line.split(|c| !inside(c))
        .any(|word| word.ends_with("-fake") || word.ends_with("_fake"))
}

/// Findings for one manifest: every line that makes a fake a part of a program. Tests may use
/// fakes, so `dev-dependencies` are free.
pub(crate) fn findings(path: &str, manifest: &str) -> Vec<String> {
    let mut built_from = false;
    let mut found = Vec::new();
    for (number, line) in (1_usize..).zip(manifest.lines()) {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with('[') {
            built_from = is_built_from(line);
        }
        if built_from && names_a_fake(line) {
            found.push(format!(
                "{path}:{number}: a program must not contain a fake"
            ));
        }
    }
    found
}

fn search(folder: &Path, found: &mut Vec<String>) -> Result<(), String> {
    let fault = |e: std::io::Error| format!("{}: {e}", folder.display());
    for entry in fs::read_dir(folder).map_err(fault)? {
        let entry = entry.map_err(fault)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type().map_err(fault)?;
        if kind.is_dir() && !SKIPPED.contains(&name.as_str()) {
            search(&entry.path(), found)?;
        } else if kind.is_file() && name == "Cargo.toml" {
            let text = crate::output::load(&entry.path())?;
            found.extend(findings(&entry.path().display().to_string(), &text));
        }
    }
    Ok(())
}

/// Checks every manifest below the wallet folder.
pub(crate) fn check(root: &Path) -> Result<(), String> {
    let mut found = Vec::new();
    search(root, &mut found)?;
    if found.is_empty() {
        Ok(())
    } else {
        Err(found.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: DLV-007.
    #[test]
    fn a_fake_is_refused_wherever_a_program_is_built_from_it() {
        for manifest in [
            "[dependencies]\nledger-fake = { path = \"x\" }",
            "[dependencies]\nledger = { package = \"ledger-fake\", path = \"x\" }",
            "[dependencies]\nledger-fake.workspace = true",
            "[dependencies.ledger-fake]\npath = \"x\"",
            "[dependencies.ledger]\npackage = \"ledger-fake\"",
            "[build-dependencies]\nledger-fake = \"1\"",
            "[target.'cfg(unix)'.dependencies]\nledger-fake = \"1\"",
            "[workspace.dependencies]\nledger = { package = \"ledger-fake\" }",
        ] {
            assert!(!findings("m", manifest).is_empty(), "{manifest}");
        }
    }

    // Verifies: DLV-007.
    #[test]
    fn tests_may_use_a_fake() {
        let manifest = "[package]\nname = \"ledger-fake\"\n[dependencies]\nledger = \"1\" # ledger-fake\n\
                        [dev-dependencies]\nwallets-fake = { path = \"x\" }";
        assert_eq!(findings("m", manifest), Vec::<String>::new());
    }
}
