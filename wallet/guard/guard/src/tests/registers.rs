// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The registers that the decision rests on: how a key or right of the staff gets in and out, and
//! which policy the guard accepts whoever has signed it.

use proofs::{
    Currency, Date, Effect, Exit, Hash, Money, ProofClass, StaffContent, StaffKey, StaffKeys,
    StaffKind, Word as _,
};

use super::bench::{money, noon, policy_content, text};
use super::cell::Cell;
use super::staff::{CONSOLE, PORTAL, assigned, credential, signed};
use crate::policy::{Cap, CapKind, CapOf, CapValue, PolicyContent, bounds};
use crate::request::StaffSignature;
use crate::staff::entries::{EntryKind, StaffEntry, Taking, take_ceremony};
use crate::staff::{PERSONS, RIGHTS, StaffList, When};
use crate::time::{DAY, HOUR, MINUTE, SECOND, after, before};

/// Persons 1 and 2 administer persons and rights.
fn list() -> StaffList {
    let mut list = StaffList {
        credentials: (1..=3).map(credential).collect(),
        ..StaffList::default()
    };
    list.assigned = [1, 2]
        .into_iter()
        .flat_map(|n| [assigned(n, PERSONS), assigned(n, RIGHTS)])
        .collect();
    list
}

fn person(n: u64) -> proofs::StaffId {
    super::bench::id("stf", n)
}

/// A first key of the new person `n`, without signatures yet.
fn first_key(n: u64, key: u8) -> StaffEntry {
    let public = super::bench::Pair::new(230 + key).public;
    StaffEntry {
        kind: EntryKind::FirstKey,
        staff: person(n),
        credential: Some(vec![key; 16]),
        public_key: Some(public),
        rights: Vec::new(),
        group: None,
        first_day: Date::new(2026, 1, 1).ok(),
        last_day: Date::new(2027, 1, 1).ok(),
        signatures: Vec::new(),
    }
}

fn content(entry: &StaffEntry) -> StaffContent {
    StaffContent {
        kind: StaffKind::Access,
        op: text("staff.Change"),
        reference: text(&entry.staff.write()),
        digest: Hash::of(entry.complete().unwrap().as_bytes()),
        effect: Effect::Loosens,
        amount: None,
        currency: None,
        to: None,
        not_before: before(noon(), HOUR),
        expires: after(noon(), HOUR),
    }
}

/// The entry, signed by these persons at these origins.
fn by(mut entry: StaffEntry, signers: &[(u8, &str)]) -> StaffEntry {
    let content = content(&entry);
    let signatures: Vec<StaffSignature> = signers
        .iter()
        .map(|(n, origin)| signed(*n, &content, origin))
        .collect();
    entry.signatures = signatures;
    entry
}

fn take(list: &mut StaffList, entry: &StaffEntry) -> bool {
    let cell = Cell::new();
    let when = When {
        now: noon(),
        day_begins: 0,
        origins: &cell.home.origins,
    };
    Taking::new(when, 24 * HOUR).take(list, entry).is_some()
}

const BOTH: &[(u8, &str)] = &[(1, PORTAL), (2, CONSOLE)];

// Verifies: GRD-009.
#[test]
fn a_new_key_needs_two_administrators_over_exactly_this_entry() {
    let good = by(first_key(7, 7), BOTH);
    assert!(take(&mut list(), &good));
    assert!(!take(&mut list(), &by(first_key(7, 7), &[(1, PORTAL)])));
    assert!(!take(
        &mut list(),
        &by(first_key(7, 7), &[(1, PORTAL), (1, PORTAL)])
    ));
    assert!(!take(
        &mut list(),
        &by(first_key(7, 7), &[(1, PORTAL), (3, CONSOLE)])
    ));
    // Signed for another key, then exchanged.
    let mut swapped = good.clone();
    swapped.public_key = first_key(7, 8).public_key;
    assert!(!take(&mut list(), &swapped));
    let mut known = first_key(7, 7);
    known.credential = Some(vec![1; 16]);
    assert!(!take(&mut list(), &by(known, BOTH)));
    let mut rights = first_key(7, 7);
    rights.rights = vec![PERSONS.into()];
    assert!(!take(&mut list(), &by(rights, BOTH)));
    // A person who has ended never returns.
    let mut gone = list();
    gone.gone.insert(person(7).write());
    assert!(!take(&mut gone, &good));
}

// Verifies: GRD-009.
#[test]
fn taking_away_needs_one_and_acts_at_once() {
    let mut list = list();
    assert!(take(&mut list, &by(first_key(7, 7), BOTH)));
    // A further first key in a later request is refused: the person is known.
    assert!(!take(&mut list, &by(first_key(7, 8), BOTH)));
    let end = StaffEntry {
        kind: EntryKind::PersonEnd,
        credential: None,
        public_key: None,
        first_day: None,
        last_day: None,
        ..first_key(7, 7)
    };
    assert!(!take(&mut list, &by(end.clone(), &[(3, PORTAL)])));
    assert!(take(&mut list, &by(end, &[(1, PORTAL)])));
    assert!(list.gone.contains(&person(7).write()));
}

// Verifies: GRD-009.
#[test]
fn a_right_waits_and_is_approved_in_the_safety_console() {
    let assignment = StaffEntry {
        kind: EntryKind::Assignment,
        credential: None,
        public_key: None,
        rights: vec![RIGHTS.into()],
        ..first_key(7, 7)
    };
    let mut list = list();
    assert!(!take(
        &mut list,
        &by(assignment.clone(), &[(1, PORTAL), (2, PORTAL)])
    ));
    assert!(take(&mut list, &by(assignment, BOTH)));
    let cell = Cell::new();
    let mut when = When {
        now: noon(),
        day_begins: 0,
        origins: &cell.home.origins,
    };
    assert!(!list.has(&person(7).write(), RIGHTS, when));
    when.now = after(noon(), DAY);
    assert!(list.has(&person(7).write(), RIGHTS, when));
}

// Verifies: GRD-009.
#[test]
fn a_ceremony_adds_only_keys_that_were_never_there() {
    let key = |n: u64, id: u8| {
        let public = super::bench::Pair::new(230 + id).public;
        let days = (
            Date::new(2026, 1, 1).unwrap(),
            Date::new(2027, 1, 1).unwrap(),
        );
        StaffKey::new(person(n), &[id; 16], &public, days).unwrap()
    };
    let ceremony = |keys| StaffKeys {
        n: 1,
        before: None,
        keys,
    };
    let mut list = StaffList::default();
    assert!(take_ceremony(&mut list, &ceremony(vec![key(7, 7)]), noon()).is_some());
    assert!(take_ceremony(&mut list, &ceremony(vec![key(8, 7)]), noon()).is_none());
    list.gone.insert(person(9).write());
    assert!(take_ceremony(&mut list, &ceremony(vec![key(9, 9)]), noon()).is_none());
}

fn holds(change: impl FnOnce(&mut PolicyContent)) -> bool {
    let first = policy_content();
    let mut content = policy_content();
    change(&mut content);
    bounds::hold(&content, Some(&first))
}

fn party_day(content: &mut PolicyContent) -> &mut Cap {
    let found = content
        .caps
        .iter_mut()
        .find(|c| c.kind == CapKind::PartyDay);
    found.unwrap()
}

fn amount(minor: u64) -> CapValue {
    CapValue::Amount(money(minor))
}

// Verifies: GRD-021.
#[test]
fn a_policy_outside_the_hard_bounds_is_refused() {
    assert!(bounds::hold(&policy_content(), None));
    assert!(holds(|_| ()));
    assert!(!holds(|c| c.quiet_period = 24 * HOUR - 1));
    assert!(!holds(|c| c.quiet_period = 168 * HOUR + 1));
    assert!(!holds(|c| c.destination_wait = 4 * HOUR - 1));
    assert!(!holds(|c| c.loosen_wait = 24 * HOUR - 1));
    assert!(!holds(|c| c.cover_wait = 10 * SECOND + 1));
    assert!(!holds(|c| c.watch_silence = 15 * MINUTE + 1));
    assert!(!holds(|c| c.watch_silence_stop = 121 * MINUTE));
    assert!(!holds(|c| c.card_deadline = 801));
    assert!(!holds(|c| party_day(c).value = amount(60_000_001)));
    assert!(!holds(|c| party_day(c).value = amount(2_999_999)));
    assert!(!holds(|c| party_day(c).reduced = amount(12_000_001)));
    assert!(!holds(|c| party_day(c).value = CapValue::Count(5)));
    assert!(!holds(|c| party_day(c).of = CapOf::Exit(Exit::Bank)));
    assert!(!holds(|c| {
        let twice = party_day(c).clone();
        c.caps.push(twice);
    }));
    // A cap that the first policy does not have: the class debit.
    assert!(!holds(|c| c.caps.push(Cap {
        kind: CapKind::Single,
        of: CapOf::Class(ProofClass::Debit),
        value: amount(1),
        reduced: amount(0),
    })));
    assert!(!holds(|c| c.staff_step = vec![money(100_000_001)]));
    assert!(!holds(|c| c.cover_allowance = vec![money(1_000_001)]));
    let dollars = Money::new(1, Currency::read("USD").unwrap()).unwrap();
    assert!(!holds(move |c| c.staff_step = vec![dollars]));
    assert!(!holds(|c| c.sign_rate = 1));
    assert!(!holds(|c| c.sign_rate = u32::MAX));
}

// Verifies: GRD-021.
#[test]
fn everything_that_lets_more_through_is_loosening() {
    let old = policy_content();
    let loosens = |change: fn(&mut PolicyContent)| {
        let mut new = old.clone();
        change(&mut new);
        bounds::loosens(&new, &old)
    };
    assert!(!loosens(|_| ()));
    assert!(!loosens(|c| party_day(c).value = amount(11_000_000)));
    assert!(!loosens(|c| c.quiet_period += 1));
    assert!(loosens(|c| party_day(c).value = amount(12_000_001)));
    assert!(loosens(|c| party_day(c).reduced = amount(3_000_001)));
    assert!(loosens(|c| {
        c.caps.pop();
    }));
    assert!(loosens(|c| c.quiet_period -= 1));
    assert!(loosens(|c| c.destination_wait -= 1));
    assert!(loosens(|c| c.loosen_wait -= 1));
    assert!(loosens(|c| c.cover_wait -= 1));
    assert!(loosens(|c| c.watch_silence += 1));
    assert!(loosens(|c| c.watch_silence_stop += 1));
    assert!(loosens(|c| c.sign_rate += 1));
    assert!(loosens(|c| c.staff_step = vec![money(10_000_001)]));
    assert!(loosens(|c| c.cover_allowance = vec![money(500_001)]));
}
