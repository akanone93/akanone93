// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a call without a person may read for its purpose.
#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use std::num::NonZeroU32;

use kit_contract::{Module, Principal, Value};
use kit_ids::{CellId, FixedClock, Instant, SeededRandom};
use kit_request::{PurposeRefusal, Purposes, Rule};

fn at(millis: i64) -> Instant {
    Instant::from_unix_millis(1_900_000_000_000 + millis).unwrap()
}

// Verifies: ARC-088.
#[test]
fn a_purpose_gives_its_fields_at_its_rate() {
    let rule = Rule {
        caller: Module::Cards,
        purpose: "card.List",
        fields: &["name", "language"],
        per_minute: 3,
    };
    let twice = Purposes::new(vec![rule, rule], NonZeroU32::MIN);
    let foreign = Purposes::new(
        vec![Rule {
            purpose: "transfer.ListPayees",
            ..rule
        }],
        NonZeroU32::MIN,
    );
    assert!(twice.is_none() && foreign.is_none());
    let purposes = Purposes::new(vec![rule], NonZeroU32::MIN).unwrap();
    let clock = FixedClock::new(at(0));
    let cell = CellId::new(&clock, &SeededRandom::new(1));
    let cards = Principal::module(cell, Module::Cards, "card.List").unwrap();
    let ask = |who: &Principal, fields: &[&str], records| purposes.ask(who, fields, records, at(0));
    let more = ask(&cards, &["name", "language", "date_of_birth"], 1);
    assert_eq!(more.err(), Some(PurposeRefusal::Field));
    assert_eq!(ask(&cards, &[], 1).err(), Some(PurposeRefusal::Field));
    let other = Principal::module(cell, Module::Cards, "card.Get");
    if let Some(other) = other {
        assert_eq!(
            ask(&other, &["name"], 1).err(),
            Some(PurposeRefusal::Unknown)
        );
    }
    let public = Principal::public(cell, kit_contract::Channel::App);
    assert_eq!(
        ask(&public, &["name"], 1).err(),
        Some(PurposeRefusal::Unknown)
    );
    let granted = ask(&cards, &["name"], 2).unwrap();
    let mut record = kit_contract::Object::new();
    record.insert("name".into(), Value::from("n"));
    record.insert("language".into(), Value::from("l"));
    granted.keep(&mut record);
    assert_eq!(record.keys().collect::<Vec<_>>(), ["name"]);
    let above = ask(&cards, &["name"], 2);
    assert!(matches!(above, Err(PurposeRefusal::Rate(_))));
}
