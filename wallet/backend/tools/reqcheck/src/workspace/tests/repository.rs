// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules, applied to this repository.

use std::fs;
use std::path::Path;

use super::expected::{DISALLOWED, LINTS};
use crate::workspace::listing::{Listing, list};
use crate::workspace::{
    borders, exceptions, features, floats, libraries, manifests, settings, toml,
};

const NONE: Vec<String> = Vec::new();

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.."))
}

fn read(path: &str) -> String {
    String::from_utf8_lossy(&fs::read(root().join(path)).unwrap()).into_owned()
}

fn listing() -> Listing {
    let all = list(root()).unwrap();
    assert!(all.files.len() > 1000, "too few files: {}", all.files.len());
    all
}

/// The files below `wallet/` with this ending, with paths relative to it and their content.
fn wallet_files(ending: &str) -> Vec<(String, String)> {
    let found: Vec<(String, String)> = listing()
        .files
        .iter()
        .filter(|path| path.ends_with(ending))
        .filter_map(|path| Some((path.strip_prefix("wallet/")?.to_owned(), read(path))))
        .collect();
    assert_ne!(found, [], "no file ends in {ending}");
    found
}

// Verifies: ARC-090.
#[test]
fn every_crate_inherits_the_lints_and_forbids_unsafe_code() {
    let all = wallet_files("/Cargo.toml");
    let findings: Vec<String> = all
        .iter()
        .flat_map(|(path, text)| manifests::manifest_findings(path, text))
        .collect();
    assert_eq!(findings, NONE);
}

// Verifies: ARC-090.
#[test]
fn every_crate_is_compiled_by_the_gates() {
    let all = wallet_files("/Cargo.toml");
    assert_eq!(manifests::membership_findings(&all), NONE);
    assert_eq!(manifests::gate_findings(&read("mk/wallet.mk")), NONE);
}

// Verifies: ARC-090, QLT-051.
#[test]
fn no_settings_of_cargo_loosen_the_lints() {
    let findings: Vec<String> = listing()
        .files
        .iter()
        .filter(|path| path.starts_with("wallet/") || path.starts_with(".cargo/"))
        .filter(|path| settings::is_cargo_settings(path))
        .flat_map(|path| settings::cargo_settings_findings(path, &read(path)))
        .collect();
    assert_eq!(findings, NONE);
}

// Verifies: ARC-090.
#[test]
fn every_library_stands_in_a_list_of_the_supply_chain() {
    let lists: Vec<(String, String)> = libraries::LISTS
        .iter()
        .filter(|(list, _)| root().join("wallet").join(list).is_file())
        .map(|(list, _)| ((*list).to_owned(), read(&format!("wallet/{list}"))))
        .collect();
    let locks = wallet_files("/Cargo.lock");
    assert_ne!(libraries::locked(&locks).len(), 0);
    assert_eq!(libraries::library_findings(&locks, &lists), NONE);
}

// Verifies: QLT-051.
#[test]
fn the_settings_are_in_the_repository_and_as_the_standards_say() {
    let paths: Vec<String> = listing()
        .files
        .iter()
        .filter_map(|path| Some(path.strip_prefix("wallet/")?.to_owned()))
        .collect();
    assert_eq!(settings::settings_findings(&paths), NONE);
    let clippy = read("wallet/clippy.toml");
    assert_eq!(settings::clippy_findings(&clippy, &DISALLOWED), NONE);
    let workspaces: Vec<(String, String)> = wallet_files("/Cargo.toml")
        .into_iter()
        .filter(|(_, text)| toml::read(text).unwrap().contains_key("workspace"))
        .collect();
    assert!(workspaces.len() >= 2);
    assert_eq!(manifests::differing_lints(&workspaces, LINTS), NONE);
    let standards = read("wallet/docs/rust-standards.md");
    let block = standards.split("```toml\n").nth(1).unwrap();
    let block = block.split("```").next().unwrap();
    assert_eq!(toml::read(block), toml::read(LINTS));
}

// Verifies: QLT-051.
#[test]
fn every_disallowed_path_of_a_used_library_was_seen_to_work() {
    let used = wallet_files("/Cargo.toml");
    let locks = wallet_files("/Cargo.lock");
    let findings = settings::unproven_findings(&DISALLOWED, &used, &locks);
    assert_eq!(findings, NONE);
}

// Verifies: QLT-051.
#[test]
fn every_exception_from_a_lint_has_its_reason() {
    let findings = exceptions::exception_findings(&wallet_files(".rs"));
    assert_eq!(findings, NONE);
}

// Verifies: VER-030.
#[test]
fn no_program_takes_its_time_or_random_values_from_a_test() {
    let findings: Vec<String> = wallet_files("/Cargo.toml")
        .iter()
        .flat_map(|(path, text)| features::feature_findings(path, text))
        .collect();
    assert_eq!(findings, NONE);
}

// Verifies: ARC-050.
#[test]
fn no_crate_that_handles_money_uses_floating_point() {
    let findings = floats::float_findings(&wallet_files(".rs"), &floats::PERMITTED);
    assert_eq!(findings, NONE);
}

// Verifies: ARC-006.
#[test]
fn nothing_outside_the_wallet_depends_on_it() {
    let all = listing();
    let outside = all.files.iter().filter(|path| !path.starts_with("wallet/"));
    let findings: Vec<String> = outside
        .flat_map(|path| borders::outside_findings(path, &read(path)))
        .collect();
    assert_eq!(findings, NONE);
    assert_eq!(borders::link_findings(&all.others), NONE);
}

// Verifies: ARC-006.
#[test]
fn the_wallet_uses_the_platform_only_in_its_published_form() {
    let all = listing();
    let own = all.files.iter().filter(|path| path.starts_with("wallet/"));
    let mut tops: Vec<&str> = all
        .files
        .iter()
        .filter_map(|p| p.split('/').next())
        .collect();
    tops.dedup();
    assert!(tops.contains(&"studio") && tops.contains(&"wallet"));
    let findings: Vec<String> = own
        .flat_map(|path| {
            let package = package(path, &all.files);
            borders::inside_findings(path, package, &read(path), &tops)
        })
        .collect();
    assert_eq!(findings, NONE);
}

/// The nearest folder above a file that holds a manifest.
fn package<'a>(path: &'a str, files: &[String]) -> &'a str {
    let manifests = ["Cargo.toml", "package.json", "pubspec.yaml"];
    let holds = |folder: &str| {
        let has = |name| files.binary_search(&format!("{folder}/{name}")).is_ok();
        manifests.into_iter().any(has)
    };
    let folders = path
        .rmatch_indices('/')
        .filter_map(|(end, _)| path.get(..end));
    folders.into_iter().find(|f| holds(f)).unwrap_or("wallet")
}
