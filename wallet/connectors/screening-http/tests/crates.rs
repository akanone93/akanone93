// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! This program holds only the crates of its list.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_types,
    reason = "the test asks cargo for the crates of the program"
)]

use std::process::Command;

// Verifies: ARC-001.
#[test]
fn the_program_holds_only_the_crates_of_its_list() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "connector-screening-http",
            "-e",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{lib}",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    found.sort_unstable();
    found.dedup();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../registers/parts/connector-screening-http.crates"
    );
    let listed = std::fs::read_to_string(path).unwrap_or_default();
    let listed: Vec<&str> = listed.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(found, listed, "the list {path} differs");
}
