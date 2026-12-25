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
    reason = "a test that starts, watches and kills programs may stop"
)]

mod judge;
mod proxy;
mod sample;
mod sweep;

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
        other => panic!("no flow {other}"),
    }
}
