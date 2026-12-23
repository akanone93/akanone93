// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The invented country XT as rules. Its currency without decimals is not in the register of
//! currencies; XOF and KWD, with 0 and 3 decimals, stand for its two currencies.

use std::collections::{BTreeMap, BTreeSet};

use kit_ids::Instant;
use kit_money::{Currency, Money, PositiveMoney, Ppm};
use pricing_limits::{
    Allowed, Charge, ChargePayer, CheckedFees, Code, CodeField, Condition, Facts, FeeMaximum,
    FeeRule, FeeSchedule, Finding, GiveBack, LocalZone, NumberField, Packs, Payer, PlaceMark,
    PlaceRules, Places, PricingError, PricingRefusal, Tariff, Tax, TaxBase, TaxPayer, TaxValue,
};

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn codes(texts: &[&str]) -> BTreeSet<Code> {
    texts.iter().map(|text| code(text)).collect()
}

pub(crate) fn at(text: &str) -> Instant {
    Instant::parse(text).unwrap()
}

pub(crate) fn currency(text: &str) -> Currency {
    Currency::parse(text).unwrap()
}

pub(crate) fn units(name: &str, units: i64) -> Money {
    Money::new(currency(name), units)
}

pub(crate) fn sent(name: &str, amount: i64) -> PositiveMoney {
    units(name, amount).require_positive().unwrap()
}

pub(crate) fn ppm(parts: i32) -> Ppm {
    Ppm::new(parts).unwrap()
}

pub(crate) fn is(field: CodeField, values: &[&str]) -> Condition {
    Condition::Is(field, codes(values))
}

pub(crate) fn of_type(movement_type: &str) -> Condition {
    is(CodeField::MovementType, &[movement_type])
}

pub(crate) fn amounts(from: i64, to: i64) -> Condition {
    Condition::Between(NumberField::Amount, Some(from), Some(to))
}

pub(crate) fn facts(movement_type: &str) -> Facts {
    Facts::default()
        .with(CodeField::MovementType, code(movement_type))
        .with(CodeField::Channel, code("app"))
        .with(CodeField::Role, code("customer"))
        .with(CodeField::Level, code("level2"))
}

pub(crate) fn allowed(movement_type: &str, name: &str, amounts: (i64, i64)) -> Allowed {
    Allowed {
        movement_type: code(movement_type),
        currency: currency(name),
        received_currency: None,
        channels: codes(&["app", "ussd"]),
        roles: codes(&["customer"]),
        levels: codes(&["level1", "level2", "level3"]),
        amounts,
    }
}

pub(crate) fn fee(code_text: &str, tariff: Tariff, payer: Payer) -> Charge {
    Charge {
        code: code(code_text),
        tariff,
        payer: ChargePayer::One(payer),
    }
}

pub(crate) fn rule(
    name: &str,
    in_currency: &str,
    when: Condition,
    charges: Vec<Charge>,
) -> FeeRule {
    FeeRule {
        code: code(name),
        currency: currency(in_currency),
        when,
        charges,
        free: None,
        give_back: GiveBack::Full,
    }
}

pub(crate) fn schedule(rules: Vec<FeeRule>) -> FeeSchedule {
    FeeSchedule {
        code: code("fees"),
        version: 1,
        effective_from: at("2027-01-01T00:00:00.000Z"),
        rules,
    }
}

fn tax(name: &str, when: Condition, base: TaxBase, value: TaxValue, payer: TaxPayer) -> Tax {
    Tax {
        code: code(name),
        place: PlaceMark::Home,
        when,
        base,
        value,
        threshold: Vec::new(),
        payer,
        account: code(&format!("tax_{name}")),
    }
}

/// Rules of a place without any value.
pub(crate) fn empty_place() -> PlaceRules {
    PlaceRules {
        zone: LocalZone::with_rule("<+0545>-5:45<+0645>,M3.5.5/2,M10.5.5/2").unwrap(),
        taxes: Vec::new(),
        limits: Vec::new(),
        fees_max: Vec::new(),
        fees_not_above: Vec::new(),
        increase_notice_days: 45,
        raise_delay_hours: 24,
    }
}

/// Testland: tide tax on the amount, service tax on fees, a levy above 10,000, and at most 200
/// for a transfer.
pub(crate) fn testland() -> PlaceRules {
    let source = TaxPayer::Party(Payer::Source);
    let transfer = || of_type("p2p_transfer");
    let share = |parts| TaxValue::Share(ppm(parts));
    let levy = TaxValue::Fixed(vec![units("XOF", 25)]);
    PlaceRules {
        taxes: vec![
            tax("tide", transfer(), TaxBase::Amount, share(2_000), source),
            tax(
                "service",
                Condition::always(),
                TaxBase::Fee,
                share(175_000),
                TaxPayer::PayerOfFee,
            ),
            Tax {
                threshold: vec![units("XOF", 10_000)],
                ..tax("levy", transfer(), TaxBase::Amount, levy, source)
            },
        ],
        fees_max: vec![FeeMaximum {
            movement_type: code("p2p_transfer"),
            amounts: (0, i64::MAX),
            largest: units("XOF", 200),
        }],
        ..empty_place()
    }
}

pub(crate) fn packs(home: PlaceRules) -> Packs {
    Packs::new(code("XT"), BTreeMap::from([(code("XT"), home)])).unwrap()
}

/// The fees of an institution of Testland: 150 for a transfer, 1% from the merchant.
pub(crate) fn testland_fees() -> FeeSchedule {
    schedule(vec![
        rule(
            "transfer",
            "XOF",
            of_type("p2p_transfer"),
            vec![fee("transfer_fee", Tariff::fixed(150), Payer::Source)],
        ),
        rule(
            "merchant",
            "XOF",
            of_type("merchant_payment"),
            vec![fee(
                "merchant_fee",
                Tariff::share(ppm(10_000)),
                Payer::Receiver,
            )],
        ),
    ])
}

pub(crate) fn testland_products() -> Vec<Allowed> {
    vec![
        allowed("p2p_transfer", "XOF", (1, 500_000)),
        allowed("merchant_payment", "XOF", (1, 500_000)),
    ]
}

pub(crate) fn checked_testland() -> (CheckedFees, Packs) {
    let packs = packs(testland());
    let fees = CheckedFees::check(testland_fees(), &testland_products(), &packs).unwrap();
    (fees, packs)
}

pub(crate) fn nowhere() -> Places {
    Places::default()
}

/// The finding of a refused set of rules.
pub(crate) fn finding<T>(result: Result<T, PricingError>) -> Finding {
    match result {
        Err(PricingError::Refused(PricingRefusal::RuleSetInvalid(finding))) => *finding,
        Err(other) => panic!("another refusal: {other}"),
        Ok(_) => panic!("the rules were accepted"),
    }
}
