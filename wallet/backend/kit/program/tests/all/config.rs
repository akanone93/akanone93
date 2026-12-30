// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::time::Duration;

use kit_program::config::{ConfigFault, Settings};

const KNOWN: &[&str] = &[
    "server.listen",
    "server.health",
    "server.shutdownGrace",
    "keys.folder",
];

fn read(file: &str, variables: &[(&str, &str)]) -> Result<Settings, ConfigFault> {
    let variables = variables
        .iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()));
    Settings::read(file, variables, KNOWN)
}

// Verifies: ARC-042.
#[test]
fn a_doubled_or_unknown_setting_is_refused_without_its_value() {
    let secret = "hunter2-secret";
    let twice = format!("keys.folder = /a\nkeys.folder = /{secret}");
    let cases: &[(&str, &[(&str, &str)], ConfigFault)] = &[
        (&twice, &[], ConfigFault::Twice("keys.folder")),
        (
            "keys.folder = /a",
            &[("WALLET_KEYS_FOLDER", secret)],
            ConfigFault::Twice("keys.folder"),
        ),
        ("\n# note\nhunter2-secret", &[], ConfigFault::Line(3)),
        ("hunter2-secret = 1", &[], ConfigFault::UnknownLine(1)),
        (
            "",
            &[("WALLET_KEY_FOLDER", secret)],
            ConfigFault::UnknownVariable("WALLET_KEY_FOLDER".to_owned()),
        ),
    ];
    for (file, variables, expected) in cases {
        let fault = read(file, variables).unwrap_err();
        assert_eq!(&fault, expected);
        assert!(!format!("{fault} {fault:?}").contains(secret));
    }
    let good = read(
        "keys.folder = /a",
        &[("WALLET_SERVER_SHUTDOWN_GRACE", "5s"), ("HOME", "/")],
    );
    let good = good.unwrap();
    assert!(!format!("{good:?}").contains("/a"));
    let grace = good.seconds("server.shutdownGrace", 30, 5..=300);
    assert_eq!(grace, Ok(Duration::from_secs(5)));
}

// Verifies: ARC-042, ARC-043.
#[test]
fn a_value_out_of_form_is_refused() {
    for path in ["relative/a", "/a/../etc", "/a/b/..", ""] {
        let settings = read(&format!("keys.folder = {path}"), &[]).unwrap();
        assert!(settings.path("keys.folder").is_err(), "{path}");
    }
    for address in [
        "localhost:1",
        "127.0.0.1",
        "127.0.0.1:0",
        "10.0.0.1:80",
        "0.0.0.0:80",
    ] {
        let settings = read(&format!("server.health = {address}"), &[]).unwrap();
        assert!(
            settings.local_address("server.health").is_err(),
            "{address}"
        );
    }
    for grace in ["4s", "301s", "30", "1m", "-5s", ""] {
        let settings = read(&format!("server.shutdownGrace = {grace}"), &[]).unwrap();
        let found = settings.seconds("server.shutdownGrace", 30, 5..=300);
        assert!(found.is_err(), "{grace}");
    }
    let empty = read("", &[]).unwrap();
    assert_eq!(
        empty.address("server.listen"),
        Err(ConfigFault::Missing("server.listen"))
    );
}
