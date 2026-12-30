// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of rust-standards.md §1, written down once. A change here needs a change there.

use crate::workspace::settings::Disallowed;

pub(super) const LINTS: &str = r#"
[workspace.lints.rust]
unsafe_code = "forbid"
unreachable_pub = "deny"
unused_must_use = "deny"
missing_docs = "warn"

[workspace.lints.clippy]
all = { level = "deny", priority = -1 }
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "deny"
unimplemented = "deny"
indexing_slicing = "deny"
arithmetic_side_effects = "deny"
float_arithmetic = "deny"
as_conversions = "deny"
await_holding_lock = "deny"
disallowed_methods = "deny"
disallowed_types = "deny"
dbg_macro = "deny"
print_stdout = "deny"
"#;

const fn method(path: &'static str) -> Disallowed {
    Disallowed {
        list: "disallowed-methods",
        path,
        proven: None,
    }
}

const fn kind(path: &'static str) -> Disallowed {
    Disallowed {
        list: "disallowed-types",
        path,
        proven: None,
    }
}

/// An entry of a library, with the version with which clippy was seen to refuse it.
const fn seen(entry: Disallowed, version: &'static str) -> Disallowed {
    Disallowed {
        proven: Some(version),
        ..entry
    }
}

pub(super) const DISALLOWED: [Disallowed; 36] = [
    // The system clock
    method("std::time::SystemTime::now"),
    method("std::time::SystemTime::elapsed"),
    method("std::time::Instant::now"),
    method("std::time::Instant::elapsed"),
    seen(method("tokio::time::Instant::now"), "1"),
    seen(method("jiff::Timestamp::now"), "1"),
    seen(method("jiff::ZonedDateTime::now"), "1"),
    // Random sources
    seen(method("uuid::Uuid::new_v4"), "1"),
    seen(method("uuid::Uuid::now_v7"), "1"),
    seen(method("rand::random"), "0.10"),
    seen(method("rand::rng"), "0.10"),
    seen(method("getrandom::fill"), "0.4"),
    seen(method("aws_lc_rs::rand::fill"), "1"),
    seen(method("aws_lc_rs::rand::SystemRandom::new"), "1"),
    kind("std::hash::RandomState"),
    // Environment variables
    method("std::env::var"),
    method("std::env::var_os"),
    method("std::env::vars"),
    method("std::env::vars_os"),
    // Tasks and channels without a limit
    seen(method("tokio::spawn"), "1"),
    method("std::sync::mpsc::channel"),
    seen(method("tokio::sync::mpsc::unbounded_channel"), "1"),
    // Processes
    method("std::process::exit"),
    method("std::process::abort"),
    kind("std::process::Command"),
    seen(kind("tokio::process::Command"), "1"),
    // Evidence of a caller, built only by the request layer
    seen(method("kit_contract::Session::proven"), "0"),
    seen(method("kit_contract::Approved::proven"), "0"),
    seen(method("kit_contract::Signed::proven"), "0"),
    seen(method("kit_contract::Signed::proven_twice"), "0"),
    seen(method("kit_contract::ActingFor::proven"), "0"),
    seen(method("kit_contract::Principal::with_kept"), "0"),
    // The default hasher, and floating point
    kind("std::collections::HashMap"),
    kind("std::collections::HashSet"),
    kind("f32"),
    kind("f64"),
];
