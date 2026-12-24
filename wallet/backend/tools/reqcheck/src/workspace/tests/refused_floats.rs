// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ways to calculate with floating point in a crate that handles money, each refused.

use super::files;
use crate::workspace::floats::{Permitted, float_findings};

const MONEY: &str = "backend/kit/money/src/ppm.rs";

fn found(path: &str, text: &str) -> usize {
    float_findings(&files(&[(path, text)]), &[]).len()
}

// Verifies: ARC-050.
#[test]
fn refuses_floating_point_without_a_named_type() {
    for text in [
        "fn a(v: i64) { let p = 0.015_f64.mul_add(1, 0); }",
        "let a = \"1\".parse::<f64>();",
        "let a: f32 = b;",
        "use std::f64::consts;",
        "let a = 1f32;",
        "let a = 1_f64;",
        "let a = 1.5;",
        "let a = 1.;",
        "let a = (1.).floor();",
        "let a = 1_000.25;",
        "let a = 1e3;",
        "let a = 2E-3;",
        "let a = 1_e3;",
        "let a = 1.\n5;",
        "for a in 1..2. {}",
        "for a in 1. .. b {}",
        "let a = [0, 0.5];",
        "let a = wait.as_secs_f64();",
        "let a = wait.mul_f32(b);",
        "let a: std::ffi::c_double = b;",
        "let a = r#f64::from(b);",
        "macro_rules! a { () => { 1.5 } }",
    ] {
        assert_eq!(found(MONEY, text), 1, "{text}");
    }
}

// Verifies: ARC-050.
#[test]
fn whole_numbers_fields_and_ranges_are_kept() {
    for text in [
        "let a = 1_000_i64;",
        "let a = 5usize + 5_isize;",
        "let a = 0x1f64 + 0xe3 + 0b1 + 0o7;",
        "let a = b.0.1;",
        "let a = b.0.1.2;",
        "for a in 0..10 {}",
        "for a in 0..=10 {}",
        "for a in b.0..b.1 {}",
        "let a = [b[1..], b[..2], b[3..4]];",
        "let a = 1.max(2);",
        "let a = 10_i64.pow(2);",
        "// 1.5 as f64\nlet a = \"1.5 f64\";",
        "let float_topup = FloatTopup;",
        "let a = 0xf32;",
    ] {
        assert_eq!(found(MONEY, text), 0, "{text}");
    }
}

// Verifies: ARC-050.
#[test]
fn the_rule_holds_in_every_crate_that_handles_money_and_in_its_tests() {
    for path in [
        "backend/kit/money/tests/a.rs",
        "backend/modules/ledger/src/lib.rs",
        "guard/src/main.rs",
        "proofs/src/content/movement.rs",
    ] {
        assert_eq!(found(path, "let a = 1.5;"), 1, "{path}");
    }
    assert_eq!(found("backend/tools/a/src/lib.rs", "let a = 1.5;"), 0);
}

// Verifies: ARC-050.
#[test]
fn an_exception_covers_one_use_in_one_file_and_needs_a_reason() {
    let entry = |code, reason| Permitted {
        path: MONEY,
        code,
        reason,
    };
    let source = files(&[(MONEY, "let a = 1.5;"), ("guard/src/a.rs", "let a = 1.5;")]);
    let judged = |entry: Permitted| float_findings(&source, &[entry]);
    assert_eq!(
        judged(entry("1.5", "a share of time, never of money")),
        ["wallet/guard/src/a.rs:1: `1.5` is floating point in a crate that handles money"]
    );
    assert_eq!(judged(entry("1.5", " ")).len(), 2);
    assert_eq!(judged(entry("2.5", "not in the file")).len(), 3);
}
