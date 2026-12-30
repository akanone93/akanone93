// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How a scope is held, by the reason of its orders (W-0026 point 2). Orders are put where
//! `receive` puts them; signed statements go through `receive` in the tests of the programs.

use super::*;

const PERSON: &str = "party:pty_01jv0000000000000000000000";

struct NoStaff;

impl LiftKeys for NoStaff {
    fn signed(&self, _: &str, _: &[u8], _: &[u8]) -> bool {
        false
    }
}

fn at(millis: u64) -> Instant {
    Instant::from_millis(millis).unwrap_or_else(|_| unreachable!("a small number is a time"))
}

fn scope(text: &str) -> Scope {
    Scope::read(text).unwrap_or_else(|_| unreachable!("the scope of the test is one"))
}

/// A receiver with one standing order for the person for each reason, with its end.
fn holding(orders: &[(&str, Option<u64>)]) -> Receiver<NoStaff> {
    let word = |text: &str| {
        Text::read(text).unwrap_or_else(|_| unreachable!("the word of the test is one"))
    };
    let source = Source {
        issuer: word("watch"),
        audience: word("part"),
        cell: CellId::read("cel_01jv000000e00800000000000c")
            .unwrap_or_else(|_| unreachable!("the cell of the test is one")),
        env: Env::Test,
        keys: Keys::new(Vec::new()).unwrap_or_else(|_| unreachable!("no keys are a set")),
    };
    let mut receiver = Receiver::new(source, NoStaff, 1_000);
    for (n, (reason, until)) in (1..).zip(orders) {
        let standing = Standing {
            until: until.map(at),
            level: None,
            own: own_stop(&scope(PERSON), reason),
        };
        receiver.restrict(n, PERSON.to_owned(), standing);
    }
    receiver
}

fn held(orders: &[(&str, Option<u64>)]) -> Held {
    holding(orders).held(&scope(PERSON), at(50))
}

// Verifies: TRS-012.
#[test]
fn only_own_stops_hold_as_an_own_stop() {
    assert_eq!(held(&[]), Held::No);
    assert_eq!(held(&[("own_stop", None)]), Held::Own);
    assert_eq!(held(&[("own_stop", None), ("own_stop", None)]), Held::Own);
    // Only a person has an own stop.
    assert!(!own_stop(&scope("key:abc"), "own_stop"));
    assert!(!own_stop(&scope("cell"), "own_stop"));
}

// Verifies: IDN-124.
#[test]
fn another_or_an_unknown_reason_holds_everything() {
    assert_eq!(held(&[("fraud", None)]), Held::Full);
    assert_eq!(held(&[("own_stop_", None)]), Held::Full);
    assert_eq!(held(&[("own_stop", None), ("fraud", None)]), Held::Full);
    assert_eq!(held(&[("fraud", None), ("own_stop", None)]), Held::Full);
}

// Verifies: IDN-124.
#[test]
fn an_order_that_has_ended_by_itself_does_not_count() {
    assert_eq!(held(&[("fraud", Some(50))]), Held::No);
    assert_eq!(held(&[("fraud", Some(51))]), Held::Full);
    assert_eq!(held(&[("own_stop", None), ("fraud", Some(10))]), Held::Own);
    assert_eq!(held(&[("own_stop", Some(10)), ("fraud", None)]), Held::Full);
}

// Verifies: PRF-010.
#[test]
fn a_gap_or_a_conflict_holds_everything() {
    let now = at(50);
    let mut gap = holding(&[("own_stop", None)]);
    gap.heard(1, now);
    assert_eq!(gap.held(&scope(PERSON), now), Held::Full);
    assert_eq!(gap.held(&scope("key:abc"), now), Held::Full);
    let mut conflict = holding(&[]);
    conflict.conflict = true;
    assert_eq!(conflict.held(&scope(PERSON), now), Held::Full);
}
