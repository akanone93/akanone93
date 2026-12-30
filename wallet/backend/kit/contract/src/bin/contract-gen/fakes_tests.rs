// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What counts as a part of a program.

#![allow(clippy::unwrap_used)]

use kit_contract::Value;
use serde_json::json;

use super::findings;

fn package(name: &str, dependencies: &Value, features: &Value) -> Value {
    let kind = if name == "engine" { "bin" } else { "lib" };
    json!({
        "id": name, "name": name, "dependencies": dependencies, "features": features,
        "targets": [{ "kind": [kind] }],
    })
}

/// A workspace with one program, a library and the two crates that no program may contain.
fn workspace(program: &Value, of_program: &Value, library: &Value) -> String {
    let on_kit = json!([{ "name": "kit-contract", "kind": null, "features": ["fake"] }]);
    let features = json!({ "fake": [], "suite": [], "default": [] });
    let all = ["library", "risk-fake", "kit-contract"];
    let node = |id: &str| {
        let others = all.iter().filter(|other| **other != id);
        let deps: Vec<Value> = others.map(|other| json!({ "pkg": other })).collect();
        json!({ "id": id, "deps": deps })
    };
    json!({
        "packages": [
            package("engine", program, of_program),
            package("library", library, &json!({ "tools": ["dep:risk-fake"] })),
            package("risk-fake", &on_kit, &json!({})),
            package("kit-contract", &json!([]), &features),
        ],
        "workspace_members": ["engine", "library", "risk-fake", "kit-contract"],
        "resolve": { "nodes": [node("engine"), node("library"), node("risk-fake")] },
    })
    .to_string()
}

// Verifies: DLV-007.
// Example: DLV-007/a.
#[test]
fn a_program_that_contains_a_fake_is_named_with_the_crate() {
    let direct = json!([{ "name": "risk-fake", "kind": null }]);
    let found = findings(&workspace(&direct, &json!({}), &json!([]))).unwrap();
    assert_eq!(
        found,
        [
            "engine contains kit-contract with the feature fake",
            "engine contains the fake risk-fake",
        ]
    );
}

// Verifies: DLV-007.
#[test]
fn a_fake_is_found_however_it_comes_in() {
    let none = json!({});
    let library = json!([{ "name": "library", "kind": null }]);
    let tools = json!([{ "name": "library", "kind": null, "features": ["tools"] }]);
    let optional = json!([{ "name": "risk-fake", "kind": null, "optional": true }]);
    let on_fake = json!([{ "name": "risk-fake", "kind": "build" }]);
    let renamed = json!([{ "name": "risk-fake", "kind": null, "rename": "risk" }]);
    for (program, features, inner) in [
        (&renamed, &none, &json!([])),
        (&on_fake, &none, &json!([])),
        (&library, &none, &on_fake),
        (&tools, &none, &optional),
        (&optional, &json!({ "demo": ["dep:risk-fake"] }), &json!([])),
        (&library, &json!({ "demo": ["library/tools"] }), &optional),
    ] {
        let found = findings(&workspace(program, features, inner)).unwrap();
        let wanted = "engine contains the fake risk-fake".to_owned();
        assert!(found.contains(&wanted), "{program} {features}: {found:?}");
    }
    let kit = json!([{ "name": "kit-contract", "kind": null, "features": ["suite"] }]);
    let found = findings(&workspace(&kit, &none, &json!([]))).unwrap();
    assert_eq!(
        found,
        ["engine contains kit-contract with the feature suite"]
    );
}

// Verifies: DLV-007.
#[test]
fn a_library_is_checked_too_but_not_with_the_feature_of_its_suite() {
    let none = json!({});
    let on_fake = json!([{ "name": "risk-fake", "kind": null }]);
    let found = findings(&workspace(&json!([]), &none, &on_fake)).unwrap();
    assert!(found.contains(&"library contains the fake risk-fake".to_owned()));
    let optional = json!([{ "name": "risk-fake", "kind": null, "optional": true }]);
    let found = findings(&workspace(&json!([]), &none, &optional)).unwrap();
    assert_eq!(found, Vec::<String>::new());
}

// Verifies: DLV-007.
#[test]
fn tests_may_use_a_fake() {
    let none = json!({});
    let library = json!([
        { "name": "library", "kind": null },
        { "name": "risk-fake", "kind": "dev" },
        { "name": "kit-contract", "kind": null },
        { "name": "kit-contract", "kind": "dev", "features": ["fake", "suite"] },
    ]);
    let optional = json!([{ "name": "risk-fake", "kind": null, "optional": true }]);
    let found = findings(&workspace(&library, &none, &optional)).unwrap();
    assert_eq!(found, Vec::<String>::new());
    assert!(findings("{}").is_err() && findings("").is_err());
}
