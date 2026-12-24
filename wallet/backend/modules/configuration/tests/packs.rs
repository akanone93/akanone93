// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The delivered packs of the test countries.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use configuration::pack::{Pack, placed};
use configuration::values::Setting;

const XT: &[u8] = include_bytes!("../../../../countries/xt/pack.json");
const XU: &[u8] = include_bytes!("../../../../countries/xu/pack.json");
const XB: &[u8] = include_bytes!("../../../../countries/xb/pack.json");
const XV: &[u8] = include_bytes!("../../../../countries/xv/pack.json");

fn number(pack: &Pack, key: &str, day: &str, place: &str) -> Option<Setting> {
    pack.at(key, day, place).map(|v| v.value.clone())
}

// Verifies: CFG-061.
#[test]
fn the_packs_of_the_test_countries_hold_every_key() {
    Pack::load(XT, None).unwrap();
    Pack::load(XU, Some(XB)).unwrap();
    Pack::load(XV, Some(XB)).unwrap();
}

// Verifies: CFG-060, CFG-066.
#[test]
fn every_fault_is_returned_with_its_place() {
    let bad = br#"{"country":"XT","packVersion":"1","groups":{"a":[
        {"key":"no.such"},{"key":"ages.customerMin","value":"x","direction":"max","extra":1}]}}"#;
    let faults = Pack::read(bad).unwrap_err().join("\n");
    for wanted in [
        "no.such: unknown key",
        "direction",
        "unit",
        "source",
        "readOn",
        "value",
        "unknown member extra",
    ] {
        assert!(faults.contains(wanted), "{wanted}: {faults}");
    }
    assert!(Pack::load(XU, None).unwrap_err().join("").contains("base"));
    assert!(
        Pack::load(XU, Some(XT))
            .unwrap_err()
            .join("")
            .contains("not the one named")
    );
    let short = br#"{"country":"XT","packVersion":"1","groups":{}}"#;
    let missing = Pack::load(short, None).unwrap_err();
    assert!(missing.contains(&"pack.data.location: missing".to_owned()));
}

// Verifies: CFG-063, CFG-066.
// Example: CFG-063/a.
#[test]
fn a_place_gets_the_stricter_value_and_borrows_none() {
    let xu = Pack::load(XU, Some(XB)).unwrap();
    let xv = Pack::load(XV, Some(XB)).unwrap();
    let day = "2027-03-01";
    let age = |place| number(&xu, "ages.customerMin", day, place);
    assert_eq!(age("XU-B"), Some(Setting::Number(21)));
    assert_eq!(age("XU-C"), Some(Setting::Number(18)));
    assert_eq!(xu.holder("debits.noticeDays", day), Some("XU"));
    assert_eq!(xv.holder("debits.noticeDays", day), Some("XB"));
    let limit = |d| number(&xu, "limits.level1.dayMax", d, "XU-A");
    assert_eq!(limit("2027-06-30"), Some(Setting::Number(2_000_000)));
    assert_eq!(limit("2027-07-01"), Some(Setting::Number(2_000)));
    let cooling = placed(&xu, &xv, "loans.coolingOffDays", day).unwrap();
    assert_eq!(cooling.value, Setting::Number(10));
    assert!(xv.on("taxes.documents", day).is_none());
    assert!(placed(&xu, &xv, "taxes.documents", day).is_none());
}
