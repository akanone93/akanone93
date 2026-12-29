// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! No setting of a test runner repeats a failed test (`VER-130`).

#![allow(clippy::unwrap_used)]

use std::path::Path;

/// The files that tell how the tests of the wallet system are run, from `wallet/`.
const SETTINGS: [&str; 5] = [
    "Makefile",
    "portal/package.json",
    "portal/playwright.config.ts",
    "portal/bunfig.toml",
    "scripts/orders/t.sh",
];

/// Settings that must not stand there if nobody has read them.
const RUNNERS: [&str; 2] = [".config/nextest.toml", "backend/.config/nextest.toml"];

// Verifies: VER-130.
#[test]
fn no_test_runner_repeats_a_failed_test() {
    let wallet = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files: Vec<_> = SETTINGS.iter().map(|name| wallet.join(name)).collect();
    for entry in std::fs::read_dir(wallet.join("../mk")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("wallet") {
            files.push(path);
        }
    }
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap().to_lowercase();
        for word in ["retries", "retry", "rerun", "flaky"] {
            assert!(!text.contains(word), "{}: {word}", file.display());
        }
    }
    for runner in RUNNERS {
        assert!(!wallet.join(runner).exists(), "{runner}");
    }
}
