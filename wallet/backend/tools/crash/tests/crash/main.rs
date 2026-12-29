// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The crash test: a program is killed with SIGKILL at each step boundary of a flow, started
//! again and compared with a run that nothing stopped (`VER-051`). The program is this test
//! binary, started again as a child. The normal tests stop at a spread of boundaries; the full
//! run, at every one (`VER-052`), is `cargo test -p crash --test crash -- --ignored full`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a test that starts, watches and kills programs may stop"
)]

mod judge;
mod payment;
mod proxy;
mod sample;
mod sweep;

// The world of the tests of `movement`, over the real ledger, wallets and limits, read and run
// as it stands.
#[path = "../../../../modules/movement/tests/server/canonical.rs"]
mod canonical;
#[allow(dead_code, reason = "a part of the world of movement")]
#[path = "../../../../modules/movement/tests/server/fixtures.rs"]
mod fixtures;
#[allow(dead_code, reason = "a part of the world of movement")]
#[path = "../../../../modules/movement/tests/server/outside.rs"]
mod outside;
#[allow(dead_code, reason = "a part of the world of movement")]
#[path = "../../../../modules/movement/tests/server/pins.rs"]
mod pins;
#[allow(dead_code, reason = "a part of the world of movement")]
#[path = "../../../../modules/movement/tests/server/sea.rs"]
mod sea;
#[allow(dead_code, reason = "a part of the world of movement")]
#[path = "../../../../modules/movement/tests/server/store.rs"]
mod store;
#[allow(dead_code, reason = "a part of the world of movement")]
#[path = "../../../../modules/movement/tests/server/world.rs"]
mod world;

/// The migrations that the world of movement asks for.
mod states {
    pub(crate) fn migrations() -> Vec<kit_db::Migration> {
        [
            ledger::MIGRATIONS,
            pricing_limits::MIGRATIONS,
            wallets::MIGRATIONS,
            movement::MIGRATIONS,
        ]
        .concat()
    }
}

/// The program that is killed: does nothing unless a test gave it orders.
#[test]
#[ignore = "started by the tests that kill it"]
fn child() {
    let Ok(orders) = std::env::var(judge::ORDERS) else {
        return;
    };
    let words: Vec<&str> = orders.split(' ').collect();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    match words[0] {
        "sample" => runtime.block_on(sample::flow::child(&words[1..])),
        "payment" => runtime.block_on(payment::child::child(&words[1..])),
        other => panic!("no flow {other}"),
    }
}
