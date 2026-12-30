// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of a country pack at their edges: what is one unit past the form is refused.

use pricing_limits::{
    CodeField, Condition, Measure, Payer, Scope, TaxPayer, TaxValue, place_rules,
};
use serde_json::{Value, json};

use crate::country::pack;
use crate::support::{code, currency, ppm, units};

fn read(key: &'static str, value: Value) -> Option<pricing_limits::PlaceRules> {
    let mut held = pack();
    held.1.insert(key, value);
    place_rules(&held, &[currency("ETB")]).ok()
}

fn taxed(base: &str, rate: &str, payer: &str) -> Option<pricing_limits::Tax> {
    let entry = json!([{"name": "duty", "base": base, "rate": rate, "payer": payer}]);
    read("taxes.list", entry).map(|mut rules| rules.taxes.remove(0))
}

#[test]
fn a_rate_has_digits_and_at_most_four_decimals() {
    for (text, parts) in [
        ("12", 120_000),
        ("12.5", 125_000),
        ("0.0001", 1),
        ("0", 0),
        ("100", 1_000_000),
    ] {
        let value = taxed("fee", text, "fee_payer").unwrap().value;
        assert_eq!(value, TaxValue::Share(ppm(parts)), "{text}");
    }
    for text in ["", ".5", "1.00001", "+1", "1.+5", "-1", "1,5", "a"] {
        assert!(taxed("fee", text, "fee_payer").is_none(), "{text}");
    }
}

#[test]
fn a_tax_falls_on_the_named_payer_and_a_net_price_only_on_purchases() {
    for (word, payer) in [
        ("buyer", Payer::Source),
        ("seller", Payer::Receiver),
        ("institution", Payer::Institution),
    ] {
        let tax = taxed("amount", "1", word).unwrap();
        assert_eq!(tax.payer, TaxPayer::Party(payer));
        assert_eq!(tax.when, Condition::always());
    }
    assert!(taxed("amount", "1", "nobody").is_none());
    let on_goods = taxed("net_price", "1", "buyer").unwrap();
    let Condition::Is(CodeField::MovementType, types) = on_goods.when else {
        panic!("another condition")
    };
    assert!(types.contains(&code("merchant_payment")) && !types.contains(&code("p2p_transfer")));
}

#[test]
fn hours_of_a_window_are_read_to_the_minute() {
    let window = |from: &str, to: &str| {
        let entry = json!([{"from": from, "to": to, "types": ["p2p_transfer"], "amount": 500}]);
        let rules = read("limits.windows", entry)?;
        let found = rules
            .limits
            .into_iter()
            .find(|(_, limit)| limit.hours.is_some());
        Some(found?.1)
    };
    let night = window("20:30", "06:59").unwrap();
    let hours = night.hours.as_ref().unwrap();
    assert_eq!(hours.hours.minutes(), (1_230, 419));
    assert_eq!(night.maximum, Some(500));
    for (from, to) in [
        ("20:60", "06:00"),
        ("24:00", "06:00"),
        ("20", "06:00"),
        ("6:00", "06:00"),
    ] {
        assert!(window(from, to).is_none(), "{from} {to}");
    }
}

#[test]
fn the_largest_fee_has_one_or_two_bands_and_none_is_no_law() {
    let read = |value| read("fees.max", value).map(|rules| rules.fees_max);
    let two = json!({"p2p_transfer": {"upTo": "1000", "fee": "5", "above": "9"}});
    let bands: Vec<_> = read(two).unwrap();
    let found: Vec<_> = bands.iter().map(|one| (one.amounts, one.largest)).collect();
    let (low, high) = ((0, 1_000), (1_001, i64::MAX));
    assert_eq!(found, [(low, units("ETB", 5)), (high, units("ETB", 9))]);
    assert_eq!(read(json!("none")), Some(Vec::new()));
    let more = json!({"p2p_transfer": {"upTo": "1", "fee": "5", "above": "9", "more": 1}});
    assert!(read(more).is_none() && read(json!("nothing")).is_none());
    let same = read(json!({"p2p_transfer": "7"})).unwrap();
    assert_eq!(
        (same[0].amounts, same[0].largest),
        ((0, i64::MAX), units("ETB", 7))
    );
}

#[test]
fn a_balance_is_counted_by_wallet_and_a_payment_by_person() {
    let rules = place_rules(&pack(), &[currency("ETB")]).unwrap();
    let limit = |name: &str| {
        let mut all = rules.limits.iter().map(|(_, limit)| limit);
        all.find(|limit| limit.code.as_str() == name).unwrap()
    };
    let balance = limit("limits.level1.balanceMax.ETB");
    assert_eq!(
        (balance.measure, balance.scope),
        (Measure::Balance, Scope::Wallet)
    );
    assert!(!balance.frees_on_return);
    let day = limit("limits.level1.dayMax.ETB");
    assert_eq!((day.measure, day.scope), (Measure::Amount, Scope::Party));
    assert!(day.frees_on_return);
}

#[test]
fn a_new_device_is_young_until_its_last_hour_and_never_with_zero_hours() {
    let young = |hours: i64| {
        let rules = read("devices.newDeviceHours", json!(hours)).unwrap();
        let mut all = rules.limits.into_iter().map(|(_, limit)| limit.when);
        all.find(|when| {
            matches!(when, Condition::Between(..)) || *when == Condition::Any(Vec::new())
        })
    };
    let field = pricing_limits::NumberField::DeviceAgeHours;
    assert_eq!(young(12), Some(Condition::Between(field, None, Some(11))));
    assert_eq!(young(0), Some(Condition::Any(Vec::new())));
}
