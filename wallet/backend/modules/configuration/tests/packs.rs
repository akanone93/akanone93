// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The delivered packs of the test countries.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::time::Duration;

use aws_lc_rs::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use configuration::checks::{Documents, places_and_levels, served};
use configuration::pack::{Pack, changes, placed};
use configuration::sign::{Cell, Trust};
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

struct Line(Vec<u8>);

fn line() -> (Line, Ed25519KeyPair) {
    let pair = Ed25519KeyPair::from_seed_unchecked(&[5; 32]).unwrap();
    (Line(pair.public_key().as_ref().to_vec()), pair)
}

impl Trust for Line {
    fn cell(&self) -> &Cell {
        unreachable!("a pack names no cell")
    }
    fn verifies(&self, _: &str, _: &str, _: &[u8], _: &[u8]) -> bool {
        false
    }
    fn loosen_wait(&self) -> Duration {
        Duration::ZERO
    }
    fn pack_signed(&self, pack: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ED25519, &self.0)
            .verify(pack, signature)
            .is_ok()
    }
}

// Verifies: CFG-060, CFG-066.
#[test]
fn a_pack_or_base_without_the_signature_of_the_release_line_is_refused() {
    let (line, pair) = line();
    let (first_signature, base_file_signature) = (pair.sign(XU), pair.sign(XB));
    let base = Some((XB, base_file_signature.as_ref()));
    Pack::load_signed((XU, first_signature.as_ref()), base, &line).unwrap();
    let wrong = Pack::load_signed((XU, base_file_signature.as_ref()), base, &line);
    assert_eq!(wrong.unwrap_err(), ["pack: signature"]);
    let unsigned = Some((XB, first_signature.as_ref()));
    let wrong = Pack::load_signed((XU, first_signature.as_ref()), unsigned, &line);
    assert_eq!(wrong.unwrap_err(), ["base: signature"]);
}

const OLD: &str = r#"{"packVersion":"1","groups":{"limits":[
 {"key":"limits.level1.dayMax","unit":"count","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-12-01","value":"50000","direction":"max"}]}}"#;

// Verifies: CFG-062, CFG-064, CFG-065.
#[test]
fn a_newer_pack_shows_what_is_not_allowed_and_removes_no_bound_by_itself() {
    let old = Pack::read(OLD.as_bytes()).unwrap();
    let smaller = Pack::read(
        OLD.replace("50000", "30000")
            .replace("\"1\"", "\"2\"")
            .as_bytes(),
    )
    .unwrap();
    let larger = Pack::read(OLD.replace("50000", "90000").as_bytes()).unwrap();
    let mut documents = Documents::new();
    let institution =
        serde_json::json!({"values":{"limits.level1.dayMax":40000},"places":["north"]});
    documents.insert(
        ("institution".to_owned(), "default".to_owned()),
        institution,
    );
    let found = changes(&old, &smaller, &documents, "2026-12-01");
    assert_eq!(found[0].not_allowed, ["institution.default"]);
    let day = "2026-12-01";
    let value = |p: &Pack| p.on("limits.level1.dayMax", day).map(|v| v.value.clone());
    assert_eq!(value(&larger.held_to(&old)), Some(Setting::Number(50_000)));
    assert_eq!(value(&smaller.held_to(&old)), Some(Setting::Number(30_000)));
    assert!(served(&documents, "north"));
    assert!(!served(&documents, "south"));
    assert!(!served(&Documents::new(), "north"));
    let mut findings = Vec::new();
    places_and_levels(day, &old, &documents, &mut findings);
    assert_eq!(findings[0].code, "place_unconfirmed");
}

// Verifies: IDN-131.
#[test]
fn a_pack_that_forbids_the_only_way_left_is_refused() {
    let with = |words: &str| {
        let pack = String::from_utf8(XT.to_vec()).unwrap().replace(
            r#""value":"none","unit":"text","direction":"set","evidence":"defined","source":{"title":"countries/xt.md","section":"authentication"}"#,
            &format!(r#""value":{words},"unit":"list","direction":"set","evidence":"defined","source":{{"title":"countries/xt.md","section":"authentication"}}"#),
        );
        assert_ne!(pack.as_bytes(), XT);
        Pack::load(pack.as_bytes(), None)
    };
    assert!(with(r#"["sms_code"]"#).is_ok());
    for words in [
        r#"["pin"]"#,
        r#"["device"]"#,
        r#"["document","face"]"#,
        r#"["no_such_way"]"#,
    ] {
        let faults = with(words).unwrap_err().join("\n");
        assert!(faults.contains("no way left"), "{words}: {faults}");
    }
}
