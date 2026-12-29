// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The list of system calls, asked as the kernel would, and the states of the quarantine.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::panic,
    reason = "a failed step stops the test; the test knows the shape of its data; small fixed numbers, and an overflow stops the test; the values are small and fixed"
)]

use std::cell::RefCell;
use std::path::Path;
use std::time::Duration;

use kit_sandbox::quarantine::{Allowed, Area, Kind, Scan, Scanner, State, Verdict, judge};
use kit_sandbox::{ChildLimits, HandFault, filter, hand};
use seccompiler::sock_filter;

const ALLOW: u32 = 0x7fff_0000;
const KILL: u32 = 0x8000_0000;

/// What the filter answers for this call: the few instructions that such a filter uses.
fn answer(program: &[sock_filter], number: u32, arguments: [u64; 6]) -> u32 {
    let mut data = vec![number, 0xc000_003e, 0, 0];
    for argument in arguments {
        data.extend([argument as u32, (argument >> 32) as u32]);
    }
    let (mut at, mut held) = (0_usize, 0_u32);
    loop {
        let line = &program[at];
        at += 1;
        let jump = |yes: bool| usize::from(if yes { line.jt } else { line.jf });
        match line.code {
            0x20 => held = data[line.k as usize / 4],
            0x54 => held &= line.k,
            0x05 => at += line.k as usize,
            0x15 => at += jump(held == line.k),
            0x25 => at += jump(held > line.k),
            0x35 => at += jump(held >= line.k),
            0x45 => at += jump(held & line.k != 0),
            0x06 => return line.k,
            other => panic!("instruction {other:#x}"),
        }
    }
}

// Verifies: ARC-081.
#[test]
fn no_call_makes_new_code_or_a_way_past_the_ports() {
    let list = filter::allow(true).unwrap();
    let call = |number, arguments| answer(&list, number, arguments);
    let (read, write_and_exec, read_write) = (1, 6, 3);
    for memory in [9, 10] {
        assert_eq!(call(memory, [0, 4096, read, 0, 0, 0]), ALLOW);
        assert_eq!(call(memory, [0, 4096, read_write, 0, 0, 0]), ALLOW);
        assert_eq!(call(memory, [0, 4096, write_and_exec, 0, 0, 0]), KILL);
    }
    assert_eq!(call(41, [2, 0x80801, 6, 0, 0, 0]), ALLOW);
    for socket in [
        [2, 2, 0, 0, 0, 0],
        [2, 1, 262, 0, 0, 0],
        [16, 3, 0, 0, 0, 0],
    ] {
        assert_eq!(call(41, socket), KILL);
    }
    assert_eq!(call(44, [3, 0, 1, 0x2000_0000, 0, 0]), KILL);
    assert_eq!(call(56, [0x11, 0, 0, 0, 0, 0]), KILL);
    for forbidden in [57, 58, 59, 62, 101, 105, 165, 272, 308, 319, 322, 425] {
        assert_eq!(call(forbidden, [0; 6]), KILL, "{forbidden}");
    }
    let alone = filter::allow(false).unwrap();
    for network in [41, 42, 49, 56, 435] {
        assert_eq!(answer(&alone, network, [2, 1, 0, 0, 0, 0]), KILL);
    }
}

struct Files(Vec<u8>, RefCell<Vec<&'static str>>);

impl Area for Files {
    fn bytes(&self, _: &str) -> Option<Vec<u8>> {
        Some(self.0.clone())
    }
    fn release(&self, _: &str) -> bool {
        self.1.borrow_mut().push("released");
        true
    }
    fn delete(&self, _: &str) -> bool {
        self.1.borrow_mut().push("deleted");
        true
    }
}

struct Service(Option<Scan>);

impl Scanner for Service {
    fn scan(&self, _: &[u8]) -> Option<Scan> {
        self.0
    }
}

// Verifies: SCR-060.
// Example: SCR-060/a.
#[test]
fn a_file_leaves_quarantine_only_after_every_check() {
    const ALLOWED: Allowed = Allowed {
        size: 8,
        kinds: &[Kind::Pdf],
        pages: 2,
    };
    let pdf = |pages| {
        Some(Verdict::Read {
            kind: Kind::Pdf,
            pages,
        })
    };
    let png = Some(Verdict::Read {
        kind: Kind::Png,
        pages: 1,
    });
    let clean = Some(Scan::Clean);
    let cases = [
        (4, pdf(2), clean, State::Released),
        (4, pdf(2), None, State::Quarantined),
        (4, None, clean, State::Quarantined),
        (4, pdf(2), Some(Scan::Infected), State::Deleted),
        (4, pdf(3), clean, State::Deleted),
        (4, png, clean, State::Deleted),
        (4, Some(Verdict::Refused), clean, State::Deleted),
        (9, pdf(1), clean, State::Deleted),
    ];
    for (size, verdict, scan, expected) in cases {
        let area = Files(vec![0; size], RefCell::default());
        let state = judge(&area, &Service(scan), |_| verdict, "f", ALLOWED);
        assert_eq!(state, expected, "{size} {verdict:?} {scan:?}");
        assert_eq!(
            area.1.borrow().contains(&"released"),
            expected == State::Released
        );
    }
    assert_eq!(Verdict::of(b"read pdf 2"), pdf(2));
    for wrong in [
        &b"read exe 1"[..],
        b"read pdf -1",
        b"refused\nread pdf 1",
        b"",
    ] {
        assert_eq!(Verdict::of(wrong), None);
    }
}

// Verifies: ARC-089.
#[test]
fn a_reader_is_bounded_in_input_output_and_time() {
    let limits = ChildLimits {
        input: 1 << 20,
        output: 64,
        time: Duration::from_millis(400),
    };
    let run = |program: &str, arguments: &[&str], file: &[u8]| {
        hand(Path::new(program), arguments, file, limits)
    };
    assert_eq!(run("/bin/cat", &[], b"one"), Ok(b"one".to_vec()));
    let large = vec![0; (1 << 20) + 1];
    assert_eq!(run("/bin/cat", &[], &large), Err(HandFault::TooLarge));
    assert_eq!(run("/bin/cat", &[], &large[1..]), Err(HandFault::Output));
    assert_eq!(run("/bin/sleep", &["30"], b"x"), Err(HandFault::Time));
    assert_eq!(run("/bin/false", &[], b""), Err(HandFault::Ended(None)));
    assert_eq!(
        run("/bin/sh", &["-c", "kill -9 $$"], b""),
        Err(HandFault::Ended(Some(9)))
    );
    assert_eq!(run("/usr/bin/env", &[], b""), Ok(Vec::new()));
}
