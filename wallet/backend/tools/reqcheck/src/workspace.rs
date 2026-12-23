// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rules of the workspaces themselves: lints are inherited, unsafe code is forbidden, the
//! settings are shared, and nothing outside the wallet system depends on it.

/// Files that configure the tools once, for every workspace.
pub const SHARED_SETTINGS: [&str; 3] = ["clippy.toml", "rustfmt.toml", "rust-toolchain.toml"];

/// Names under which the same tools would read other settings.
const OTHER_SETTINGS: [&str; 3] = [".clippy.toml", ".rustfmt.toml", "rust-toolchain"];

/// Dart packages of the wallet system, by which outside code could import it.
const DART_PACKAGES: [&str; 2] = ["wallet_identity", "superapp"];

const SOURCE_EXTENSIONS: [&str; 10] = [
    "rs", "go", "dart", "ts", "tsx", "js", "mjs", "proto", "kt", "swift",
];

const MANIFESTS: [&str; 9] = [
    "Cargo.toml",
    "go.mod",
    "go.work",
    "pubspec.yaml",
    "pubspec_overrides.yaml",
    "package.json",
    "tsconfig.json",
    "build.gradle.kts",
    "settings.gradle.kts",
];

/// The lines of one TOML table without comments and blanks, with spaces around `=` kept as one.
fn table(manifest: &str, header: &str) -> Vec<String> {
    let mut inside = false;
    let mut lines = Vec::new();
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with('[') {
            inside = line == header;
        } else if inside && !line.is_empty() {
            let parts: Vec<&str> = line.splitn(2, '=').map(str::trim).collect();
            lines.push(parts.join(" = "));
        }
    }
    lines
}

/// Everything a workspace manifest says about lints, in a fixed order.
#[must_use]
pub fn lint_settings(manifest: &str) -> Vec<String> {
    let mut all = Vec::new();
    for header in ["[workspace.lints.rust]", "[workspace.lints.clippy]"] {
        let mut lines = table(manifest, header);
        lines.sort();
        all.extend(lines.into_iter().map(|line| format!("{header} {line}")));
    }
    all
}

/// Findings for one manifest of the wallet system: a package that does not inherit the
/// workspace lints, and a workspace that does not forbid unsafe code (`ARC-090`).
#[must_use]
pub fn manifest_findings(path: &str, manifest: &str) -> Vec<String> {
    let mut findings = Vec::new();
    let has = |header: &str| manifest.lines().any(|line| line.trim() == header);
    let inherits = table(manifest, "[lints]").contains(&"workspace = true".to_owned());
    if has("[package]") && !inherits {
        findings.push(format!(
            "{path}: the crate does not inherit the workspace lints"
        ));
    }
    let forbids =
        table(manifest, "[workspace.lints.rust]").contains(&"unsafe_code = \"forbid\"".to_owned());
    if has("[workspace]") && !forbids {
        findings.push(format!(
            "{path}: the workspace does not set unsafe_code to \"forbid\""
        ));
    }
    findings
}

/// Findings across workspace manifests whose lint settings differ from the first (`QLT-051`).
#[must_use]
pub fn differing_lints(workspaces: &[(String, String)]) -> Vec<String> {
    let Some((first_path, first)) = workspaces.first() else {
        return vec!["no workspace was found".to_owned()];
    };
    let expected = lint_settings(first);
    workspaces
        .iter()
        .filter(|(_, text)| lint_settings(text) != expected)
        .map(|(path, _)| format!("{path}: the lint settings differ from {first_path}"))
        .collect()
}

/// Findings for tool settings, given as paths relative to `wallet/`: a shared file that is
/// missing, or a second file that would override it (`QLT-051`).
#[must_use]
pub fn settings_findings(paths: &[String]) -> Vec<String> {
    let mut findings: Vec<String> = SHARED_SETTINGS
        .iter()
        .filter(|name| !paths.iter().any(|path| path == *name))
        .map(|name| format!("wallet/{name}: missing"))
        .collect();
    for path in paths {
        let name = path.rsplit('/').next().unwrap_or_default();
        let nested = path.contains('/') && SHARED_SETTINGS.contains(&name);
        if nested || OTHER_SETTINGS.contains(&name) {
            findings.push(format!("wallet/{path}: overrides the shared settings"));
        }
    }
    findings
}

/// Whether a file outside `wallet/` could import or depend on something (`ARC-006`).
/// Documents, the Makefile and `mk/` are not of these kinds.
#[must_use]
pub fn can_depend(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    MANIFESTS.contains(&name) || extension.is_some_and(|e| SOURCE_EXTENSIONS.contains(&e))
}

fn refers_to_wallet(line: &str, manifest: bool) -> bool {
    let line = line.trim_start();
    if line.starts_with("//") || line.starts_with('#') && !line.starts_with("#[") {
        return false;
    }
    let path = ["./wallet/", "./wallet\"", "./wallet'", "plux3/wallet/"];
    let package = DART_PACKAGES.iter().any(|name| {
        line.contains(&format!("package:{name}/"))
            || manifest && line.starts_with(&format!("{name}:"))
    });
    package || path.iter().any(|p| line.contains(p)) || manifest && line.contains("wallet/")
}

/// Findings for one file outside `wallet/`: each line that imports or depends on it (`ARC-006`).
#[must_use]
pub fn outside_findings(path: &str, text: &str) -> Vec<String> {
    if !can_depend(path) {
        return Vec::new();
    }
    let manifest = MANIFESTS.contains(&path.rsplit('/').next().unwrap_or_default());
    (1_usize..)
        .zip(text.lines())
        .filter(|(_, line)| refers_to_wallet(line, manifest))
        .map(|(number, _)| format!("{path}:{number}: depends on the wallet system"))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use std::fs;
    use std::path::Path;

    const SKIPPED: [&str; 6] = [
        ".git",
        "target",
        "node_modules",
        ".dart_tool",
        "build",
        ".store",
    ];

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.."))
    }

    /// Every file below `directory`, relative to it, without following links.
    fn files(directory: &Path, prefix: &str, found: &mut Vec<String>) {
        for entry in fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() && !SKIPPED.contains(&name.as_str()) {
                files(&entry.path(), &format!("{prefix}{name}/"), found);
            } else if kind.is_file() {
                found.push(format!("{prefix}{name}"));
            }
        }
    }

    fn wallet_files() -> Vec<String> {
        let mut found = Vec::new();
        files(&root().join("wallet"), "", &mut found);
        found.sort();
        found
    }

    fn manifests() -> Vec<(String, String)> {
        wallet_files()
            .into_iter()
            .filter(|path| path.rsplit('/').next() == Some("Cargo.toml"))
            .map(|path| {
                let text = fs::read_to_string(root().join("wallet").join(&path)).unwrap();
                (path, text)
            })
            .collect()
    }

    // Verifies: ARC-090.
    #[test]
    fn every_crate_inherits_the_lints_and_forbids_unsafe_code() {
        let all = manifests();
        assert!(all.len() >= 3, "too few manifests: {}", all.len());
        let findings: Vec<String> = all
            .iter()
            .flat_map(|(path, text)| manifest_findings(path, text))
            .collect();
        assert_eq!(findings, Vec::<String>::new());
    }

    // Verifies: ARC-090.
    #[test]
    fn refuses_a_crate_or_workspace_that_loosens_the_rules() {
        let own = "[package]\nname = \"a\"\n[lints.rust]\nunsafe_code = \"allow\"\n";
        assert_eq!(manifest_findings("a", own).len(), 1);
        let off = "[package]\n[lints]\n# workspace = true\n";
        assert_eq!(manifest_findings("b", off).len(), 1);
        let deny = "[workspace]\n[workspace.lints.rust]\nunsafe_code = \"deny\"\n";
        assert_eq!(manifest_findings("c", deny).len(), 1);
        assert_eq!(manifest_findings("d", "[workspace]\n").len(), 1);
    }

    // Verifies: QLT-051.
    #[test]
    fn the_settings_are_in_the_repository_and_equal_everywhere() {
        assert_eq!(settings_findings(&wallet_files()), Vec::<String>::new());
        let workspaces: Vec<(String, String)> = manifests()
            .into_iter()
            .filter(|(_, text)| text.lines().any(|line| line == "[workspace]"))
            .collect();
        assert!(workspaces.len() >= 2);
        assert_ne!(
            lint_settings(&workspaces.first().unwrap().1),
            Vec::<String>::new()
        );
        assert_eq!(differing_lints(&workspaces), Vec::<String>::new());
    }

    // Verifies: QLT-051.
    #[test]
    fn refuses_missing_overriding_or_differing_settings() {
        let mut paths: Vec<String> = SHARED_SETTINGS.map(str::to_owned).to_vec();
        paths.push("backend/clippy.toml".to_owned());
        paths.push("guard/.rustfmt.toml".to_owned());
        assert_eq!(settings_findings(&paths).len(), 2);
        assert_eq!(settings_findings(&[]).len(), 3);
        let strict = "[workspace.lints.clippy]\npanic = \"deny\"\n".to_owned();
        let loose = "[workspace.lints.clippy]\npanic = \"warn\"\n".to_owned();
        let pair = [("a".to_owned(), strict), ("b".to_owned(), loose)];
        assert_eq!(differing_lints(&pair).len(), 1);
        assert_eq!(differing_lints(&[]).len(), 1);
    }

    // Verifies: ARC-006.
    #[test]
    fn nothing_outside_the_wallet_depends_on_it() {
        let mut found = Vec::new();
        for entry in fs::read_dir(root()).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().unwrap();
            if kind.is_file() {
                found.push(name);
            } else if kind.is_dir() && name != "wallet" && !SKIPPED.contains(&name.as_str()) {
                files(&entry.path(), &format!("{name}/"), &mut found);
            }
        }
        let findings: Vec<String> = found
            .iter()
            .filter(|path| can_depend(path))
            .flat_map(|path| {
                let bytes = fs::read(root().join(path)).unwrap();
                outside_findings(path, &String::from_utf8_lossy(&bytes))
            })
            .collect();
        assert_eq!(findings, Vec::<String>::new());
    }

    // Verifies: ARC-006.
    #[test]
    fn refuses_imports_and_dependencies_from_outside() {
        let samples = [
            ("backend/a.go", "\t\"github.com/x/plux3/wallet/proofs\""),
            (
                "studio/a.ts",
                "import { a } from '../../wallet/portal/kit';",
            ),
            (
                "apps/a.dart",
                "import 'package:wallet_identity/wallet_identity.dart';",
            ),
            ("tools/a.rs", "#[path = \"../../wallet/proofs/src/lib.rs\"]"),
            ("x/Cargo.toml", "proofs = { path = \"../wallet/proofs\" }"),
            ("go.work", "\t./wallet/backend"),
            ("pubspec.yaml", "  - wallet/app/superapp"),
            ("apps/pubspec.yaml", "  superapp: any"),
        ];
        for (path, text) in samples {
            assert_eq!(outside_findings(path, text).len(), 1, "{path}: {text}");
        }
        assert_eq!(
            outside_findings("Makefile", "include wallet/x.mk"),
            Vec::<String>::new()
        );
        assert_eq!(
            outside_findings("docs/a.md", "see ../wallet/README.md"),
            Vec::<String>::new()
        );
        assert_eq!(
            outside_findings("tools/a.go", "// see ../wallet/README.md"),
            Vec::<String>::new()
        );
        assert_eq!(
            outside_findings("tools/a.go", "skip := \"wallet/\""),
            Vec::<String>::new()
        );
    }
}
