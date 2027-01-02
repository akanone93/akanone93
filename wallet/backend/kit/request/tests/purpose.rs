// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a call without a person may read for its purpose.
#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use std::num::NonZeroU32;

use kit_contract::{Module, Principal, Value};
use kit_ids::{CellId, FixedClock, Instant, SeededRandom};
use kit_request::{PurposeRefusal, Purposes, Rule};
use serde_json::json;

fn at(millis: i64) -> Instant {
    Instant::from_unix_millis(1_900_000_000_000 + millis).unwrap()
}

// Verifies: ARC-088.
#[test]
fn a_purpose_gives_its_fields_at_its_rate() {
    let rule = Rule {
        caller: Module::Cards,
        operation: "party.Get",
        purpose: "card.List",
        fields: vec!["name".to_owned(), "language".to_owned()],
        per_minute: 3,
    };
    let twice = Purposes::new(vec![rule.clone(), rule.clone()], NonZeroU32::MIN);
    let foreign = Purposes::new(
        vec![Rule {
            purpose: "transfer.ListPayees",
            ..rule.clone()
        }],
        NonZeroU32::MIN,
    );
    assert!(twice.is_none() && foreign.is_none());
    let purposes = Purposes::new(vec![rule], NonZeroU32::MIN).unwrap();
    let clock = FixedClock::new(at(0));
    let cell = CellId::new(&clock, &SeededRandom::new(1));
    let cards = Principal::module(cell, Module::Cards, "card.List").unwrap();
    let ask = |who: &Principal, fields: &[&str], records| {
        purposes.ask(who, "party.Get", fields, records, at(0))
    };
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

// Verifies: ARC-088.
#[test]
fn the_rules_of_a_file_give_their_members_and_no_other() {
    let file = "instances 2\n\
        party.Get cards card.List 2 partyId,data.name,others.name\n";
    let purposes = Purposes::read(file).unwrap();
    let clock = FixedClock::new(at(0));
    let cell = CellId::new(&clock, &SeededRandom::new(1));
    let cards = Principal::module(cell, Module::Cards, "card.List").unwrap();
    assert!(purposes.governs("party.Get") && purposes.governs("identity.GetEvidence"));
    assert!(!purposes.governs("party.CheckRight") && !purposes.governs("card.List"));
    let granted = purposes.admit(&cards, "party.Get", 1, at(0)).unwrap();
    // Each of the two instances has one of the two in a minute.
    let above = purposes.admit(&cards, "party.Get", 1, at(0));
    assert!(matches!(above, Err(PurposeRefusal::Rate(_))));
    let other = purposes.admit(&cards, "party.GetMasked", 1, at(0));
    assert_eq!(other.err(), Some(PurposeRefusal::Unknown));
    let mut answer = json!({"partyId": "p", "secret": "s",
        "data": {"name": "n", "phone": "f"},
        "others": [{"name": "n", "phone": "f"}, "loose"]});
    granted.keep(answer.as_object_mut().unwrap());
    let kept = json!({"partyId": "p", "data": {"name": "n"}, "others": [{"name": "n"}]});
    assert_eq!(answer, kept);
    for wrong in [
        "party.Get cards card.List 2 partyId",
        "instances 3\nparty.Get cards card.List 2 partyId",
        "instances 1\nparty.Get cards transfer.ListPayees 2 partyId",
        "instances 1\nparty.Nothing cards card.List 2 partyId",
        "instances 1\nparty.Get nobody card.List 2 partyId",
        "instances 1\nparty.Get cards card.List 2 ",
        "instances 1\nparty.Get cards card.List usual partyId",
        "instances 61\nparty.Get cards card.List standard partyId",
    ] {
        assert!(Purposes::read(wrong).is_none(), "{wrong}");
    }
}

// Verifies: ARC-088, SCR-037.
#[test]
fn the_standard_rate_is_lower_for_what_is_about_persons() {
    let file = "instances 2\n\
        party.Get cards card.List standard partyId\n\
        wallet.Get cards card.List standard wallet\n";
    let purposes = Purposes::read(file).unwrap();
    let cell = CellId::new(&FixedClock::new(at(0)), &SeededRandom::new(1));
    let cards = Principal::module(cell, Module::Cards, "card.List").unwrap();
    // Each of the two instances has half of it.
    for (operation, most) in [("party.Get", 30), ("wallet.Get", 300)] {
        assert!(purposes.admit(&cards, operation, most, at(0)).is_ok());
        let above = purposes.admit(&cards, operation, 1, at(0));
        assert!(matches!(above, Err(PurposeRefusal::Rate(_))), "{operation}");
    }
}
