// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Slow answers, broken sessions and inputs that come twice.

use kit_ids::PartyId;
use reach::ussd::{Answered, Interrupted, Resume, Return, Times, answered, resume, step_key};

use crate::gateway::{Gateway, Stopped};
use crate::platform::{Closed, Store};
use crate::road::{NUMBER, Phone, TO, person};
use crate::words::{english, payment, step};

fn times() -> Times {
    Times::new(120, 3, 300, 180).unwrap()
}

// Verifies: RCH-054, RCH-055, PLT-041. Times outside their bounds are refused.
#[test]
fn the_times_keep_their_bounds() {
    for (session, page, resume, operator) in [
        (29, 3, 300, 180),
        (181, 3, 300, 180),
        (120, 0, 300, 180),
        (120, 6, 300, 180),
        (120, 3, 59, 180),
        (120, 3, 901, 180),
        (120, 3, 300, 0),
    ] {
        assert_eq!(Times::new(session, page, resume, operator), None);
    }
    let short = Times::new(120, 3, 300, 60).unwrap();
    assert!(!short.over(59_999) && short.over(60_000));
    assert!(!times().near_limit(89_999) && times().near_limit(90_000));
}

// Verifies: RCH-054. An unknown or a late outcome ends the session; the SMS follows.
#[test]
fn a_slow_or_unknown_answer_ends_with_the_sms() {
    assert_eq!(answered(Some("ok"), 2_999, &times()), Answered::Page("ok"));
    for (outcome, took) in [(Some("ok"), 3_000), (None, 10), (None, 5_000)] {
        assert_eq!(answered(outcome, took, &times()), Answered::EndResultBySms);
    }
    let mut phone = Phone::new();
    phone.cell.silent = true;
    phone.dial("s1");
    phone.input("s1", 0, TO);
    phone.confirm("s1");
    assert_eq!(phone.approve("s1"), Answered::EndResultBySms);
    // The movement was made all the same, once, and `messages` tells it.
    assert_eq!((phone.cell.movements.len(), phone.cell.sms.len()), (1, 1));
}

// Verifies: RCH-058.
// Example: RCH-058/a.
#[test]
fn an_input_that_comes_twice_makes_one_quote_and_one_movement() {
    let mut phone = Phone::new();
    phone.dial("s1");
    let first = phone.input("s1", 0, "500.00");
    assert_eq!(phone.input("s1", 0, "500.00"), first, "the same page");
    assert_eq!(phone.cell.quotes.len(), 1);
    phone.confirm("s1");
    let one = phone.approve("s1");
    // The network delivers the PIN again: the gateway seals nothing a second time.
    let again = phone.gateway.digits("s1", b"4821".to_vec());
    assert!(matches!(again, Err(Stopped::NoSecretPage)));
    // And the platform repeats its call: the same key, the same movement.
    assert_eq!(phone.approve("s1"), one);
    assert_eq!((phone.cell.movements.len(), phone.cell.sms.len()), (1, 1));
    // A late copy of an old input takes nothing.
    assert_eq!(phone.input("s1", 0, "9999.00"), first);
    assert_eq!(phone.cell.quotes.len(), 1);
}

// Verifies: RCH-058. Keys differ between sessions and steps, and are the same for one step.
#[test]
fn a_key_is_that_of_its_session_and_step() {
    assert_eq!(step_key("s1", 2), step_key("s1", 2));
    let keys = [
        step_key("s1", 2),
        step_key("s1", 3),
        step_key("s2", 2),
        step_key("s12", 3),
        step_key("s1", 23),
    ];
    let distinct: std::collections::BTreeSet<_> = keys.iter().map(ToString::to_string).collect();
    assert_eq!(distinct.len(), keys.len());
    let written = step_key("s1", 2).to_string();
    assert!(kit_db::IdempotencyKey::parse(&written).is_ok(), "{written}");
}

// Verifies: RCH-056.
// Example: RCH-056/a.
#[test]
fn a_lost_session_goes_on_before_the_pin_and_later_starts_anew() {
    let mut phone = Phone::new();
    phone.dial("s1");
    phone.input("s1", 0, TO);
    phone.input("s1", 1, "500.00");
    phone.gateway.hung_up("s1");
    phone.store.interrupt(NUMBER);
    phone.store.now = 180_000;
    let offered = phone.comes_back(person(1), false);
    let typed = vec![TO.to_owned(), "500.00".to_owned()];
    assert_eq!(offered, Resume::Continue { typed });
    phone.store.now = 360_000;
    assert_eq!(phone.comes_back(person(1), false), Resume::Anew);
}

fn kept(private_from: Option<usize>, confirmed: Option<&str>) -> Interrupted {
    Interrupted {
        person: person(1),
        at_ms: 1_000,
        typed: vec!["98".to_owned(), "2".to_owned()],
        private_from,
        confirmed: confirmed.map(str::to_owned),
    }
}

// Verifies: RCH-056, RCH-061. Another person, another SIM and private pages.
#[test]
fn nothing_private_and_nothing_of_another_is_taken_up() {
    let back = |who: PartyId, line_changed| Return {
        person: who,
        now_ms: 2_000,
        line_changed,
    };
    let same = back(person(1), false);
    for confirmed in [None, Some("qte_1")] {
        for other in [back(person(2), false), back(person(1), true)] {
            let found = resume(kept(None, confirmed), &other, &times());
            assert_eq!(found, Resume::Anew);
        }
    }
    let typed = vec!["98".to_owned()];
    assert_eq!(
        resume(kept(Some(1), None), &same, &times()),
        Resume::Continue { typed }
    );
    assert_eq!(resume(kept(Some(0), None), &same, &times()), Resume::Anew);
    let printed = format!(
        "{:?} {:?}",
        kept(None, None),
        resume(kept(None, None), &same, &times())
    );
    assert_eq!(printed, "Interrupted(2 inputs) Continue");
}

// Verifies: RCH-057.
// Example: RCH-057/a.
#[test]
fn a_break_after_the_pin_shows_the_result_and_asks_no_pin() {
    let mut phone = Phone::new();
    phone.cell.silent = true;
    phone.dial("s1");
    phone.input("s1", 0, TO);
    phone.confirm("s1");
    phone.approve("s1");
    phone.gateway.hung_up("s1");
    phone.store.interrupt(NUMBER);
    phone.store.now = 60_000;
    let Resume::Result { of } = phone.comes_back(person(1), false) else {
        panic!("the result");
    };
    assert_eq!(phone.cell.result_of(&of), Some("MV1"));
    assert_eq!((phone.cell.movements.len(), phone.cell.sms.len()), (1, 1));
}

// Verifies: RCH-057. The answer was lost before the cell had the envelope: still no new PIN.
#[test]
fn a_break_between_pin_and_call_asks_no_pin_either() {
    let mut phone = Phone::new();
    phone.dial("s1");
    phone.input("s1", 0, TO);
    phone.confirm("s1");
    phone.store.interrupt(NUMBER);
    assert!(matches!(
        phone.comes_back(person(1), false),
        Resume::Result { .. }
    ));
    assert_eq!(phone.cell.movements.len(), 0);
}

// Verifies: PLT-086, PLT-041. Many sessions of one number take one place; the older ones end.
#[test]
fn a_number_has_one_session_however_often_it_dials() {
    let mut store = Store::new();
    for n in 0..1_000 {
        store.open(NUMBER, &format!("s{n}"));
    }
    assert_eq!(store.places(), 1);
    assert_eq!(store.input(NUMBER, "s0", 0, "1"), Err(Closed::NoSession));
    let mut gateway = Gateway::new(english());
    gateway.dialled("s1", NUMBER);
    gateway.hung_up("s1");
    let secret = step(&payment(TO), &gateway.words);
    assert_eq!(gateway.secret("s1", &secret), Err(Stopped::NoSession));
}
