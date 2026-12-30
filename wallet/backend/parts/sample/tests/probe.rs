// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a program can still do after it gave up its abilities, asked from inside a real process.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::disallowed_types,
    reason = "a failed step stops the test; small fixed numbers, and an overflow stops the test; the test starts programs and keeps its own state"
)]

use std::net::TcpListener;
use std::os::unix::process::ExitStatusExt as _;
use std::process::Command;

const ENDED_BY_THE_KERNEL: i32 = 31;

/// The code of the end, or the signal as a negative number.
fn ask(what: &str, folder: &str, port: u16) -> i32 {
    let status = Command::new(env!("CARGO_BIN_EXE_sample"))
        .args([what, folder, &port.to_string()])
        .status()
        .unwrap();
    status
        .code()
        .unwrap_or_else(|| -status.signal().unwrap_or(0))
}

// Verifies: ARC-081, ARC-002.
// Example: ARC-081/a.
#[test]
fn every_forbidden_thing_is_refused_from_inside() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("probe");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("inside"), b"own").unwrap();
    let folder = folder.to_str().unwrap();
    // Two ports that both accept, so that a refusal is one of the sandbox.
    let (listener, _other) = loop {
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let next = first.local_addr().unwrap().port().checked_add(1).unwrap();
        if let Ok(second) = TcpListener::bind(("127.0.0.1", next)) {
            break (first, second);
        }
    };
    let port = listener.local_addr().unwrap().port();
    let ended = -ENDED_BY_THE_KERNEL;
    let cases = [
        ("own-file", 1),
        ("allowed-port", 1),
        ("thread", 1),
        ("other-file", 0),
        ("upwards", 0),
        ("write", 0),
        ("other-port", 0),
        ("program", ended),
        ("udp", ended),
        ("code", ended),
        ("rights", ended),
        ("old-files", 2),
        ("old-capabilities", 2),
    ];
    let wrong: Vec<_> = cases
        .iter()
        .map(|(what, expected)| (*what, *expected, ask(what, folder, port)))
        .filter(|(_, expected, found)| expected != found)
        .collect();
    assert!(wrong.is_empty(), "(case, expected, found): {wrong:?}");
}
