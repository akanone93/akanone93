// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::path::{Path, PathBuf};

use api::{ASSERTION_HEADER, ASSERTION_LIFE, ASSERTION_TYPE};
use gateway_sim::{SimulatedPlatform, suite};

use crate::stage::{READS, all};

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| panic!("{}", path.display()))
}

fn wallet() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// Verifies: PLT-060, PLT-062, VER-112.
#[tokio::test(start_paused = true)]
async fn the_contract_suite_passes_against_the_simulator() {
    let found = suite::run(&SimulatedPlatform::new(), &all(), READS).await;
    assert_eq!(found, Vec::<String>::new());
}

// Verifies: PLT-061.
#[test]
fn one_file_pins_the_platform_and_api_reads_it_as_the_platform_writes_it() {
    let lock = read(&wallet().join("platform.lock"));
    let pinned = |name: &str| {
        let line = lock
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name} = ")));
        line.unwrap().trim_matches('"').to_owned()
    };
    assert_eq!(pinned("commit").len(), 40);
    assert_eq!(pinned("assertion-header"), ASSERTION_HEADER);
    assert_eq!(pinned("assertion-type"), ASSERTION_TYPE);
    assert_eq!(
        pinned("assertion-life-seconds"),
        ASSERTION_LIFE.as_secs().to_string()
    );
    let source = read(&wallet().join("../backend/internal/gateway/assertion.go"));
    assert!(source.contains(&format!("\"{ASSERTION_HEADER}\"")));
    assert!(source.contains(&format!("\"{ASSERTION_TYPE}\"")));
    // Every claim that the platform writes for a phone is one that `api` knows. Three are refused
    // here (`assertion.rs`): the two of a text channel, because USSD has its own way into the
    // cell, and `keys` (CR-0013), which comes only where a cell asks for it. No cell asks before
    // the sign-in reads it.
    let refused = ["channel", "factors", "keys"];
    assert!(source.contains("// Keys is absent for an upstream that does not ask for it."));
    let wire = source.split("type wireAssertion struct {").nth(1).unwrap();
    let wire = wire.split("\n}").next().unwrap();
    let known = [
        "iss", "aud", "sub", "app", "env", "org", "al", "usr", "sca", "rh", "iat", "exp", "jti",
    ];
    let written: Vec<_> = wire
        .split("json:\"")
        .skip(1)
        .map(|tag| tag.split(['"', ',']).next().unwrap())
        .filter(|name| !refused.contains(name))
        .collect();
    assert_eq!(written.len(), known.len(), "{written:?}");
    assert!(
        written.iter().all(|name| known.contains(name)),
        "{written:?}"
    );
}

fn manifests(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with("target") {
            manifests(&path, out);
        } else if path.ends_with("Cargo.toml") {
            out.push(path);
        }
    }
}

// Verifies: PLT-062.
#[test]
fn no_production_program_depends_on_the_simulator() {
    let mut found = Vec::new();
    manifests(&wallet(), &mut found);
    assert!(found.len() > 30);
    let mut users = 0;
    for path in found {
        let mut section = String::new();
        for line in read(&path).lines().map(str::trim) {
            if line.starts_with('[') {
                line.clone_into(&mut section);
            }
            let names = line.contains("gateway-sim") && !line.starts_with('#');
            if names && !section.starts_with("[package") {
                users += 1;
                let allowed = section == "[dev-dependencies]";
                assert!(allowed, "{}: {section}", path.display());
            }
        }
    }
    assert!(users > 0);
}
