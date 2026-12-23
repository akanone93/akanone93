// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Features of crates that would make time or random values predictable in a program (`VER-030`).

use super::toml::{self, Value, table_at};

/// Switches on a clock and random values that a test controls. Only tests may use it.
const FOR_TESTS: &str = "testing";

/// Lets `uuid` take its random values from elsewhere than the operating system. Nobody may use it.
const NEVER: &str = "fast-rng";

/// Findings for one manifest of the wallet system: each place outside `[dev-dependencies]` that
/// switches on the feature `testing`, of this crate or of another, and each place at all that
/// switches on `fast-rng` (`VER-030`). A feature named `testing` may switch on others of this
/// name, because it is refused itself wherever a program could reach it.
#[must_use]
pub fn feature_findings(path: &str, manifest: &str) -> Vec<String> {
    let Ok(root) = toml::read(manifest) else {
        return vec![format!("{path}: the manifest cannot be read")];
    };
    let mut places = vec![&root];
    places.extend(table_at(&root, &["workspace"]));
    let targets = table_at(&root, &["target"]).into_iter();
    places.extend(targets.flat_map(|t| t.values().filter_map(Value::table)));

    let mut found = Vec::new();
    for (kind, for_tests) in [
        ("dependencies", false),
        ("build-dependencies", false),
        ("dev-dependencies", true),
    ] {
        for (name, value) in places.iter().filter_map(|p| table_at(p, &[kind])).flatten() {
            let features = value.table().and_then(|t| t.get("features"));
            found.extend(refused(features, for_tests).map(|f| format!("`{f}` of `{name}`")));
        }
    }
    for (name, value) in table_at(&root, &["features"]).into_iter().flatten() {
        let for_tests = name == FOR_TESTS;
        found.extend(refused(Some(value), for_tests).map(|f| format!("`{f}` in `{name}`")));
    }
    for program in root.get("bin").map_or_default(Value::list) {
        let needed = program.table().and_then(|t| t.get("required-features"));
        found.extend(refused(needed, false).map(|f| format!("`{f}` of a program")));
    }
    found
        .into_iter()
        .map(|what| format!("{path}: the feature {what} is not permitted here"))
        .collect()
}

/// The refused names in a list of features. `kit-ids/testing` and `kit-ids?/testing` name the
/// feature of a dependency.
fn refused(features: Option<&Value>, for_tests: bool) -> impl Iterator<Item = &str> {
    features
        .map_or_default(Value::list)
        .iter()
        .filter_map(Value::text)
        .filter(move |feature| {
            let name = feature.rsplit('/').next();
            name == Some(NEVER) || name == Some(FOR_TESTS) && !for_tests
        })
}
