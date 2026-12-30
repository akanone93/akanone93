// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ways to bring a predictable clock or random source into a program, each refused.

use crate::workspace::features::feature_findings;

fn found(manifest: &str) -> usize {
    feature_findings("a/Cargo.toml", manifest).len()
}

// Verifies: VER-030.
#[test]
fn refuses_the_sources_of_tests_outside_of_tests() {
    for manifest in [
        "[dependencies]\nkit-ids = { path = \"../ids\", features = [\"testing\"] }\n",
        "[dependencies]\nids = { package = \"kit-ids\", features = [\"a\", \"testing\"] }\n",
        "[dependencies.kit-ids]\nfeatures = [\"testing\"]\n",
        "[build-dependencies]\nkit-ids = { features = [\"testing\"] }\n",
        "[target.'cfg(unix)'.dependencies]\nkit-ids = { features = [\"testing\"] }\n",
        "[workspace.dependencies]\nkit-ids = { features = [\"testing\"] }\n",
        "[features]\ndefault = [\"testing\"]\ntesting = []\n",
        "[features]\nfake = [\"kit-ids/testing\"]\n",
        "[features]\nfake = [\"kit-ids?/testing\"]\n",
        "[[bin]]\nname = \"a\"\nrequired-features = [\"testing\"]\n",
        "not a manifest",
    ] {
        assert_eq!(found(manifest), 1, "{manifest}");
    }
}

// Verifies: VER-030.
// Verifies: SCR-020.
#[test]
fn refuses_random_values_from_elsewhere_than_the_operating_system() {
    for manifest in [
        "[dependencies]\nuuid = { version = \"1\", features = [\"fast-rng\", \"v4\"] }\n",
        "[dev-dependencies]\nuuid = { version = \"1\", features = [\"fast-rng\"] }\n",
        "[features]\ntesting = [\"uuid/fast-rng\"]\n",
    ] {
        assert_eq!(found(manifest), 1, "{manifest}");
    }
}

// Verifies: VER-030.
#[test]
fn tests_may_use_their_sources() {
    for manifest in [
        "[dev-dependencies]\nkit-ids = { path = \"../ids\", features = [\"testing\"] }\n",
        "[target.'cfg(unix)'.dev-dependencies]\nkit-ids = { features = [\"testing\"] }\n",
        "[features]\ntesting = [\"kit-ids/testing\"]\n",
        "[dependencies]\nkit-ids = { path = \"../ids\" }\ntesting = \"1\"\n",
    ] {
        assert_eq!(found(manifest), 0, "{manifest}");
    }
}
