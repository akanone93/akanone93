// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The second look as the acting part checks it.
#![allow(clippy::unwrap_used)]

use proofs::{Effect, Hash, Instant, StaffContent, StaffKind, Word};
use wallet_receiver::{Assertions, console_approved};

const CONSOLE: &str = "https://console.invalid";

/// The signature is the origin, the person and the content.
struct Keys;

impl Assertions for Keys {
    fn origin(&self, staff: &str, content: &[u8], signature: &[u8]) -> Option<String> {
        let text = std::str::from_utf8(signature).ok()?;
        let (origin, rest) = text.split_once(' ')?;
        let good = rest.as_bytes() == [staff.as_bytes(), content].concat();
        good.then(|| origin.to_owned())
    }
}

fn w<T: Word>(text: &str) -> T {
    T::read(text).ok().unwrap()
}

// Verifies: SAF-043.
#[test]
fn only_a_signature_given_on_the_console_lets_a_change_act() {
    let complete = b"{\"amount\":\"500000000\"}";
    let at = |ms| Instant::from_millis(ms).unwrap();
    let content = StaffContent {
        kind: StaffKind::Batch,
        op: w("settlement.Release"),
        reference: w("bat_1"),
        digest: Hash::of(complete),
        effect: Effect::Neutral,
        amount: None,
        currency: None,
        to: None,
        not_before: at(1_000),
        expires: at(9_000),
    }
    .write()
    .unwrap();
    let sign = |origin: &str, who: &str| {
        let signature = [origin, " ", who, &content].concat().into_bytes();
        (who.to_owned(), signature)
    };
    let ok = |complete: &[u8], approvals: &[(String, Vec<u8>)], now| {
        console_approved(
            content.as_bytes(),
            complete,
            "stf_maker",
            approvals,
            CONSOLE,
            at(now),
            &Keys,
        )
    };
    let console = [
        sign("https://portal.invalid", "stf_a"),
        sign(CONSOLE, "stf_b"),
    ];
    assert!(ok(complete, &console, 2_000));
    assert!(!ok(complete, &console[..1], 2_000), "only the portal");
    assert!(!ok(complete, &[sign(CONSOLE, "stf_maker")], 2_000));
    assert!(!ok(b"{\"amount\":\"500000\"}", &console, 2_000));
    assert!(!ok(complete, &console, 500));
    assert!(!ok(complete, &console, 9_000));
    let mut forged = sign(CONSOLE, "stf_b");
    forged.0 = "stf_c".to_owned();
    assert!(!ok(complete, &[forged], 2_000));
}
