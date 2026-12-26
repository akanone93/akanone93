// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The schema of the warehouse extract only grows within a version.

#![allow(clippy::unwrap_used)]

use reporting::{EXTRACT_COLUMNS, EXTRACT_SCHEMA};

/// Whether each line of one version keeps every column of the line before it, in its place.
fn only_grows(lines: &[(i32, &str)]) -> bool {
    lines.windows(2).all(|pair| {
        let [(old, before), (new, after)] = pair else {
            return false;
        };
        let kept: Vec<&str> = before.split(',').collect();
        let now: Vec<&str> = after.split(',').collect();
        new > old || (new == old && now.starts_with(&kept))
    })
}

// Verifies: RPT-057.
#[test]
fn the_extract_only_grows_within_its_version() {
    let lines: Vec<(i32, &str)> = include_str!("../extract.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split_once('\t').unwrap())
        .map(|(version, columns)| (version.parse().unwrap(), columns))
        .collect();
    assert!(only_grows(&lines), "a column left or moved");
    assert_eq!(lines.last(), Some(&(EXTRACT_SCHEMA, EXTRACT_COLUMNS)));
    assert!(!only_grows(&[(1, "a,b"), (1, "b,a")]), "moved");
    assert!(!only_grows(&[(1, "a,b"), (1, "a")]), "removed");
    assert!(!only_grows(&[(2, "a"), (1, "a")]), "version back");
    assert!(only_grows(&[(1, "a"), (1, "a,b"), (2, "c")]));
}
