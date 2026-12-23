// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The committed code is the code that the `.proto` files give.

#![allow(clippy::expect_used)]

use std::path::Path;

// Verifies: ARC-008.
#[test]
#[expect(
    clippy::disallowed_types,
    reason = "the test runs the make target that generates the code"
)]
fn a_fresh_generation_equals_the_committed_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let output = std::process::Command::new("make")
        .current_dir(root)
        .args(["-f", "mk/wallet-proto.mk", "wallet-gen-check"])
        .env_remove("MAKEFLAGS")
        .output()
        .expect("make is installed");
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
