// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine with the real programs `wallet-engine` and `wallet-risk`, the module
//! configuration serving really signed releases, and a real database.
#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::similar_names,
    clippy::too_many_lines,
    reason = "a test of whole programs may stop and starts processes"
)]

#[path = "../../../../kit/program/tests/all/authority.rs"]
mod authority;
mod composed;
mod money;
mod persons;
mod seed;
mod world;

use kit_contract::Module;
use kit_request::Part;

use world::World;

// Verifies: ARC-041, ARC-042, ARC-084, CFG-047, MOV-014, MOV-061, PRL-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_movement_from_quote_to_completed() {
    let mut world = World::new().await;
    let engine = world.start_engine();
    // A part that may not call movement.
    let refused = world
        .ask(Part::Shared("pin"), Module::Lending, "Quote")
        .await;
    assert!(refused.is_none_or(|status| status == 403));
    // A hard stop of the program: it starts again and follows the snapshot anew.
    drop(engine);
    let _engine = world.start_engine();
    Box::pin(money::movements(&mut world)).await;
}

// Verifies: ARC-001.
#[test]
fn the_program_holds_only_the_crates_of_its_list() {
    let tree = [
        "tree",
        "-p",
        "engine-part",
        "-e",
        "normal",
        "--prefix",
        "none",
        "--format",
        "{lib}",
    ];
    let out = std::process::Command::new(env!("CARGO"))
        .args(tree)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    found.sort_unstable();
    found.dedup();
    let listed = include_str!("../../../../../registers/parts/engine.crates");
    let listed: Vec<&str> = listed.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(found, listed, "the list of crates differs");
}
