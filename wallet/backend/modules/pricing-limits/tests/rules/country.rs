// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::collections::{BTreeMap, BTreeSet};

use kit_money::Currency;
use pricing_limits::{CountryValues, KINDS, Stated, place_rules};
use serde_json::{Value, json};

pub(crate) struct Pack(
    pub(crate) BTreeMap<&'static str, Stated>,
    pub(crate) BTreeMap<&'static str, Value>,
);

impl CountryValues for Pack {
    fn largest(&self, key: &str) -> Stated {
        self.0.get(key).copied().unwrap_or(Stated::Absent)
    }

    fn value(&self, key: &str) -> Option<(Value, Option<Currency>)> {
        self.1
            .get(key)
            .map(|v| (v.clone(), Currency::parse("ETB").ok()))
    }
}

pub(crate) fn pack() -> Pack {
    let etb = Currency::parse("ETB").unwrap();
    let values = [
        ("calendar.timeZone", json!("Africa/Addis_Ababa")),
        ("devices.newDeviceHours", json!(12)),
        ("devices.limitRaiseDelayMinimum", json!(24)),
        ("fees.increaseNoticeDays", json!(60)),
        ("fees.max", json!({"p2p_transfer": "0"})),
        ("fees.notAbove", json!(["instant_out<=bank_transfer_out"])),
        ("limits.windows", json!("none")),
        (
            "taxes.list",
            json!([{"name": "service_duty", "base": "fee", "rate": "12.5", "payer": "fee_payer"}]),
        ),
    ];
    let limits = [
        ("limits.level1.dayMax", Stated::Units(700, etb)),
        ("limits.level2.dayMax", Stated::Unlimited),
    ];
    Pack(limits.into(), values.into())
}

// Verifies: PRL-004.
// Verifies: PRL-009.
#[test]
fn a_pack_gives_taxes_and_limits_and_an_absent_level_key_allows_nothing() {
    let etb = [Currency::parse("ETB").unwrap()];
    let rules = place_rules(&pack(), &etb).unwrap();
    assert_eq!(rules.taxes.len(), 1);
    assert_eq!(rules.taxes[0].account.as_str(), "2500");
    let maximum = |code: &str| {
        let found = rules.limits.iter().find(|(_, l)| l.code.as_str() == code);
        found.map(|(_, l)| l.maximum)
    };
    assert_eq!(maximum("limits.level1.dayMax.ETB"), Some(Some(700)));
    assert_eq!(
        maximum("limits.level2.dayMax.ETB"),
        None,
        "`none` is no limit"
    );
    assert_eq!(
        maximum("limits.level3.dayMax.ETB"),
        Some(Some(0)),
        "absent is 0"
    );
    assert_eq!(maximum("limits.level1.balanceMax.ETB"), Some(Some(0)));
    for (key, bad) in [
        (
            "taxes.list",
            json!([{"name": "x", "base": "fee", "rate": "1e2", "payer": "buyer"}]),
        ),
        ("taxes.list", json!(7)),
        ("calendar.timeZone", json!("Nowhere")),
        ("fees.max", json!({"p2p_transfer": "-1"})),
        ("limits.windows", json!([{"from": "20:00"}])),
    ] {
        let mut broken = pack();
        broken.1.insert(key, bad);
        assert!(place_rules(&broken, &etb).is_err(), "{key}");
    }
    let mut without = pack();
    without.1.remove("taxes.list");
    assert!(place_rules(&without, &etb).is_err());
}

// Verifies: PRL-038.
#[test]
fn the_table_has_every_type_of_the_document() {
    let document = include_str!("../../../../../docs/modules/movement.md");
    let section = document.split_once("## 15. Movement types").unwrap().1;
    let section = section.split("\n## ").next().unwrap();
    let written: BTreeSet<&str> = section
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name))
        .collect();
    assert!(written.len() > 40);
    let table: BTreeSet<&str> = KINDS.iter().map(|kind| kind.name).collect();
    assert_eq!(table.len(), KINDS.len());
    assert_eq!(written, table);
}
