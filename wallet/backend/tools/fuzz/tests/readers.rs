// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A short run of every reader, and every input that ever failed.
#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

use std::path::Path;
use std::time::Duration;

use fuzz::{Limits, Target, play, run, targets};

const SHORT: Limits = Limits {
    time: Duration::from_secs(20),
    inputs: 2_000,
    one: Duration::from_secs(10),
    memory: 1 << 30,
};

/// Without the key of the sender nothing is ever taken.
const SEALED: &str = "sealed-export";

// Verifies: VER-092.
#[test]
fn no_reader_ends_the_program_or_reads_its_own_writing_as_something_else() {
    std::thread::scope(|scope| {
        for target in targets() {
            scope.spawn(move || {
                let first = (target.good)().into_iter().next().unwrap();
                let taken = (target.read)(&first).unwrap().starts_with("accepted");
                assert!(taken || target.name == SEALED, "{target:?} takes no input");
                let report = run(target, 1, SHORT);
                assert_eq!(report.failed, None, "{target:?}");
                assert!(report.inputs > 0, "{target:?}");
            });
        }
    });
}

// Verifies: VER-092.
#[test]
fn every_input_that_failed_once_is_played_again() {
    let found = Path::new(env!("CARGO_MANIFEST_DIR")).join("found");
    let all = targets();
    for folder in std::fs::read_dir(found).unwrap() {
        let folder = folder.unwrap();
        if !folder.file_type().unwrap().is_dir() {
            continue;
        }
        let name = folder.file_name().into_string().unwrap();
        let target = all.iter().find(|t| t.name == name).unwrap();
        for file in std::fs::read_dir(folder.path()).unwrap() {
            let file = file.unwrap().path();
            let input = std::fs::read(&file).unwrap();
            let end = play(*target, input, SHORT.one);
            assert_eq!(end, Ok(()), "{}", file.display());
        }
    }
}

// Verifies: VER-092.
#[test]
fn a_reader_that_fails_is_found() {
    let made = |read| Target {
        name: "made",
        good: || vec![b"good".to_vec()],
        read,
    };
    let why = |read| {
        let limits = Limits {
            one: Duration::from_millis(50),
            ..SHORT
        };
        run(made(read), 1, limits).failed.unwrap().1
    };
    let stops = why(|input| {
        if input.contains(&0) {
            std::panic::resume_unwind(Box::new(()));
        }
        Ok(String::new())
    });
    assert_eq!(stops, "the reader ended the program");
    let endless = why(|input| {
        while input.is_empty() {
            std::thread::yield_now();
        }
        Ok(String::new())
    });
    assert_eq!(endless, "the reader did not end");
    assert_eq!(why(|_| Err("other".to_owned())), "other");
}
