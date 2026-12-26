// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The documents of the price kinds: what is not exactly the format is refused, and the owner
//! checks, tries and gives notice.

use std::sync::Arc;

use kit_ids::FixedClock;
use pricing_limits::{
    Allowed, Calendar, Documents, History, Packs, PastMovement, PriceDraft, PriceNotice,
    PriceOwner, Surroundings, Unreadable, commission, fees, limits, rates,
};
use serde_json::{Value, json};

use crate::support::{at, facts, nowhere, packs, sent, testland, testland_products, units};

struct Testland;

impl Surroundings for Testland {
    fn allowed(&self, _: &Documents) -> Option<Vec<Allowed>> {
        Some(testland_products())
    }

    fn packs(&self, _: &Documents) -> Option<Packs> {
        Some(packs(testland()))
    }

    fn calendar(&self, _: &Documents) -> Option<Calendar> {
        None
    }

    fn history(&self) -> Option<History> {
        let movement = PastMovement {
            amount: sent("XOF", 1_000),
            charges: units("XOF", 0),
            received: None,
            facts: facts("p2p_transfer"),
            places: nowhere(),
            limit: None,
        };
        Some(History {
            past: vec![movement.clone(); 3],
            history_days: 30,
            reference: vec![movement],
            ..History::default()
        })
    }
}

fn rule(name: &str, movement_type: &str, amount: i64) -> Value {
    json!({
        "code": name, "currency": "XOF", "giveBack": "full",
        "when": [{"fact": "movement_type", "in": [movement_type]}],
        "charges": [{"code": name, "kind": "fixed", "amount": amount, "payer": "source"}],
    })
}

fn document(amount: i64) -> Value {
    json!({
        "code": "standard", "version": 1, "effectiveFrom": "2027-01-01T00:00:00.000Z",
        "rules": [
            rule("transfer", "p2p_transfer", amount),
            rule("merchant", "merchant_payment", 10),
        ],
    })
}

fn set(fee: &Value) -> Documents {
    Documents::from([(("fees".to_owned(), "standard".to_owned()), fee.clone())])
}

fn owner() -> PriceOwner<Testland> {
    let clock = FixedClock::new(at("2027-01-01T00:00:00.000Z"));
    PriceOwner::new(Arc::new(Testland), Arc::new(clock))
}

fn faults(new: &Value) -> Vec<&'static str> {
    let (before, after) = (set(&document(150)), set(new));
    let draft = PriceDraft {
        kind: "fees",
        name: "standard",
        before: &before,
        after: &after,
    };
    owner().check(&draft).unwrap().faults
}

fn changed(path: &str, value: Value) -> Value {
    let mut found = document(150);
    *found.pointer_mut(path).unwrap() = value;
    found
}

/// A number as a document writes it.
fn number(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

// Verifies: PRL-050.
#[test]
fn a_fraction_an_unknown_field_and_a_negative_amount_refuse_a_document() {
    for amount in [
        number("1.5"),
        number("150.0"),
        json!("150"),
        json!(-1),
        json!(u64::MAX),
    ] {
        let found = fees(&changed("/rules/0/charges/0/amount", amount));
        assert_eq!(found.unwrap_err(), Unreadable::NotAWholeNumber);
    }
    let mut extra = document(150);
    extra["rules"][0]["charges"][0]["surcharge"] = json!(1);
    assert_eq!(fees(&extra).unwrap_err(), Unreadable::UnknownField);
    assert_eq!(faults(&extra), ["unknown_field"]);
    let mut condition = document(150);
    condition["rules"][0]["when"][0]["between"] = json!(1);
    assert_eq!(fees(&condition).unwrap_err(), Unreadable::UnknownField);
    for read in [
        commission(&document(1)).unwrap_err(),
        rates(&document(1)).unwrap_err(),
        limits(&document(1)).unwrap_err(),
    ] {
        assert_ne!(read, Unreadable::NotAWholeNumber);
    }
}

// Verifies: PRL-050.
#[test]
fn a_gap_an_overlap_and_broken_bands_are_findings() {
    let gap = changed("/rules/1/when/0/in", json!(["p2p_transfer_other"]));
    assert_eq!(faults(&gap), ["gap"]);
    let mut overlap = document(150);
    let again = rule("again", "p2p_transfer", 1);
    overlap["rules"].as_array_mut().unwrap().push(again);
    assert_eq!(faults(&overlap), ["overlap"]);
    let bands = |all: Value| {
        changed(
            "/rules/0/charges/0",
            json!({"code": "transfer", "kind": "bands", "bands": all, "payer": "source"}),
        )
    };
    let hole = json!([{"from": 0, "to": 10, "amount": 1}, {"from": 12, "amount": 2}]);
    assert_eq!(faults(&bands(hole)), ["bands"]);
    let twice = json!([{"from": 0, "to": 10, "amount": 1}, {"from": 10, "amount": 2}]);
    assert_eq!(faults(&bands(twice)), ["bands"]);
    let past_end = json!([{"from": 0, "to": u64::MAX, "amount": 1}]);
    assert_eq!(faults(&bands(past_end)), ["not_a_whole_number"]);
    let share = json!([{"from": 0, "share": 3_000_000_000_i64}]);
    assert_eq!(faults(&bands(share)), ["not_a_whole_number"]);
}

// Verifies: PRL-050, PRL-052.
#[test]
fn the_owner_tries_a_version_and_says_what_notice_a_rise_needs() {
    let (before, after) = (set(&document(150)), set(&document(160)));
    let draft = PriceDraft {
        kind: "fees",
        name: "standard",
        before: &before,
        after: &after,
    };
    let checked = owner().check(&draft).unwrap();
    assert_eq!(checked.faults, Vec::<&str>::new());
    let trial: Value = serde_json::from_slice(&checked.trial).unwrap();
    assert_eq!(
        (&trial["movements"], &trial["affected"]),
        (&json!(3), &json!(3))
    );
    assert_eq!(trial["incomeChange"][0]["minorUnits"], json!(30));
    let known = at("2027-01-01T00:00:00.000Z");
    let notice = |start| owner().notice(&draft, at(start), known).unwrap();
    assert_eq!(notice("2027-02-14T23:59:59.999Z"), PriceNotice::TooShort);
    assert_eq!(notice("2027-02-15T00:00:00.000Z"), PriceNotice::Due);
}
