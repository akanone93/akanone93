// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Charges, taxes, free movements and refunds.

use std::collections::BTreeMap;

use pricing_limits::{
    ChargePayer, CheckedFees, CodeField, Condition, FreeAllowance, GiveBack, LineKind, Packs,
    Payer, Period, PlaceMark, PlaceRules, Places, Price, PriceRequest, PricingError,
    PricingRefusal, Refund, Tariff, Tax, TaxBase, TaxPayer, TaxValue, give_back, price,
};
use proptest::prelude::*;

use crate::support::{
    allowed, checked_testland, code, empty_place, facts, fee, finding, is, nowhere, of_type, packs,
    ppm, rule, schedule, sent, testland, testland_fees, testland_products, units,
};

fn calculate(
    fees: &CheckedFees,
    packs: &Packs,
    movement_type: &str,
    amount: i64,
) -> Result<Price, PricingError> {
    let request = PriceRequest {
        amount: sent(fees.schedule().rules[0].currency.code(), amount),
        facts: &facts(movement_type),
        places: &nowhere(),
        free_used: 0,
    };
    price(fees, packs, &request)
}

fn line(price: &Price, name: &str, payer: Payer) -> Option<i64> {
    let mut lines = price
        .lines
        .iter()
        .filter(|line| line.code == code(name) && line.payer == payer);
    let found = lines.next().map(|line| line.amount.minor_units());
    assert!(lines.next().is_none(), "{name} stands there twice");
    found
}

// The worked example of Testland; XT-01, XT-09.
// Verifies: PRL-003, PRL-004.
#[test]
fn a_transfer_in_testland_costs_fee_service_tax_tide_tax_and_levy() {
    let (fees, packs) = checked_testland();
    let price = calculate(&fees, &packs, "p2p_transfer", 12_000).unwrap();
    assert_eq!(line(&price, "transfer_fee", Payer::Source), Some(150));
    assert_eq!(line(&price, "service", Payer::Source), Some(26));
    assert_eq!(line(&price, "tide", Payer::Source), Some(24));
    assert_eq!(line(&price, "levy", Payer::Source), Some(25));
    assert_eq!(price.source_pays, units("XOF", 12_225));
    assert_eq!(price.receiver_gets, units("XOF", 12_000));
    let accounts: Vec<_> = price
        .lines
        .iter()
        .filter_map(|line| match &line.kind {
            LineKind::Fee => None,
            LineKind::TaxOnFee { account, .. } | LineKind::TaxOnAmount { account } => Some(account),
        })
        .collect();
    assert_eq!(
        accounts,
        [&code("tax_service"), &code("tax_tide"), &code("tax_levy")]
    );
}

// XT-10.
// Verifies: PRL-004.
#[test]
fn the_levy_begins_above_its_threshold() {
    let (fees, packs) = checked_testland();
    let levy = |amount| {
        line(
            &calculate(&fees, &packs, "p2p_transfer", amount).unwrap(),
            "levy",
            Payer::Source,
        )
    };
    assert_eq!((levy(10_000), levy(10_001)), (None, Some(25)));
}

// XT-11.
// Verifies: PRL-003.
#[test]
fn a_fee_of_the_receiver_is_taken_from_the_amount() {
    let (fees, packs) = checked_testland();
    let price = calculate(&fees, &packs, "merchant_payment", 10_000).unwrap();
    assert_eq!(line(&price, "merchant_fee", Payer::Receiver), Some(100));
    assert_eq!(line(&price, "service", Payer::Receiver), Some(18));
    assert_eq!(price.source_pays, units("XOF", 10_000));
    assert_eq!(price.receiver_gets, units("XOF", 9_882));
}

// Verifies: PRL-004.
// Example: PRL-004/a.
#[test]
fn a_tax_on_the_fee_is_a_line_of_its_own() {
    let vat = Tax {
        code: code("vat"),
        place: PlaceMark::Home,
        when: Condition::always(),
        base: TaxBase::Fee,
        value: TaxValue::Share(ppm(150_000)),
        threshold: Vec::new(),
        payer: TaxPayer::PayerOfFee,
        account: code("2410"),
    };
    let packs = packs(PlaceRules {
        taxes: vec![vat],
        ..empty_place()
    });
    let charges = vec![fee("fee", Tariff::fixed(1_000), Payer::Source)];
    let rules = schedule(vec![rule("all", "ETB", Condition::always(), charges)]);
    let fees = CheckedFees::check(
        rules,
        &[allowed("p2p_transfer", "ETB", (1, 1_000_000))],
        &packs,
    )
    .unwrap();
    let price = calculate(&fees, &packs, "p2p_transfer", 20_000).unwrap();
    assert_eq!(price.source_pays.to_decimal_text(), "211.50");
    assert_eq!(line(&price, "fee", Payer::Source), Some(1_000));
    assert_eq!(line(&price, "vat", Payer::Source), Some(150));
}

/// Unionland: service duty by the place of the customer, sales tax by that of the seller.
fn union_packs() -> Packs {
    let place = |duty, sales| {
        let tax = |name: &str, mark, base, parts, payer| Tax {
            code: code(name),
            place: mark,
            when: Condition::always(),
            base,
            value: TaxValue::Share(ppm(parts)),
            threshold: Vec::new(),
            payer,
            account: code(name),
        };
        let source = TaxPayer::Party(Payer::Source);
        let duty = tax(
            "duty",
            PlaceMark::Customer,
            TaxBase::Fee,
            duty,
            TaxPayer::PayerOfFee,
        );
        let on_sale = is(CodeField::MovementType, &["merchant_payment"]);
        let sales = tax("sales", PlaceMark::Seller, TaxBase::Amount, sales, source);
        let sales = Tax {
            when: on_sale,
            ..sales
        };
        PlaceRules {
            taxes: vec![duty, sales],
            ..empty_place()
        }
    };
    let places = [
        ("XU-A", place(60_000, 40_000)),
        ("XU-B", place(60_000, 72_500)),
        ("XU-C", place(60_000, 100_000)),
        ("XV", place(120_000, 180_000)),
    ];
    let places: BTreeMap<_, _> = places
        .into_iter()
        .map(|(name, rules)| (code(name), rules))
        .collect();
    Packs::new(code("XU-A"), places).unwrap()
}

// XU-07.
// Verifies: PRL-009.
#[test]
fn each_tax_comes_from_the_place_that_its_mark_names() {
    let packs = union_packs();
    let charges = vec![fee("fee", Tariff::fixed(2_000), Payer::Source)];
    let rules = schedule(vec![
        rule("out", "USD", of_type("bank_transfer_out"), charges),
        rule("sale", "USD", of_type("merchant_payment"), Vec::new()),
    ]);
    let products = [
        allowed("bank_transfer_out", "USD", (1, 1_000_000)),
        allowed("merchant_payment", "USD", (1, 1_000_000)),
    ];
    let fees = CheckedFees::check(rules, &products, &packs).unwrap();
    let pays = |movement_type, amount, customer, seller: Option<&str>| {
        let places = Places {
            customer: Some(code(customer)),
            outlet: None,
            seller: seller.map(code),
        };
        let facts = facts(movement_type);
        let amount = sent("USD", amount);
        let request = PriceRequest {
            amount,
            facts: &facts,
            places: &places,
            free_used: 0,
        };
        price(&fees, &packs, &request)
            .unwrap()
            .source_pays
            .to_decimal_text()
    };
    assert_eq!(pays("bank_transfer_out", 200_000, "XU-A", None), "2021.20");
    assert_eq!(pays("bank_transfer_out", 200_000, "XV", None), "2022.40");
    for customer in ["XU-A", "XV"] {
        let sale = |seller| pays("merchant_payment", 1_999, customer, Some(seller));
        assert_eq!(
            [sale("XU-A"), sale("XU-B"), sale("XU-C"), sale("XV")],
            ["20.79", "21.44", "21.99", "23.59"]
        );
    }
    let unserved = Places {
        customer: Some(code("XW")),
        ..Places::default()
    };
    let facts = facts("bank_transfer_out");
    let request = PriceRequest {
        amount: sent("USD", 5),
        facts: &facts,
        places: &unserved,
        free_used: 0,
    };
    assert_eq!(
        finding(price(&fees, &packs, &request)),
        pricing_limits::Finding::PlaceUnknown(code("XW"))
    );
}

// Verifies: PRL-009.
#[test]
fn a_tax_that_two_places_could_take_is_refused() {
    let place = |mark| {
        let taxes = testland()
            .taxes
            .into_iter()
            .map(|tax| Tax { place: mark, ..tax })
            .collect();
        PlaceRules {
            taxes,
            ..empty_place()
        }
    };
    let places = BTreeMap::from([
        (code("XT"), place(PlaceMark::Customer)),
        (code("XV"), place(PlaceMark::Seller)),
    ]);
    let refused = Packs::new(code("XT"), places).unwrap_err();
    assert!(
        matches!(refused, pricing_limits::Finding::TaxFromTwoPlaces(_)),
        "{refused}"
    );
}

// Verifies: PRL-004.
#[test]
fn a_tax_without_an_amount_in_the_currency_is_refused_before_it_is_missed() {
    let products = [
        testland_products(),
        vec![allowed("p2p_transfer", "KWD", (1, 100))],
    ]
    .concat();
    let mut rules = testland_fees();
    let charges = vec![fee("f", Tariff::fixed(1), Payer::Source)];
    rules
        .rules
        .push(rule("other", "KWD", Condition::always(), charges));
    let found = finding(CheckedFees::check(rules, &products, &packs(testland())));
    assert!(
        matches!(found, pricing_limits::Finding::TaxWithoutCurrency { .. }),
        "{found}"
    );
}

fn with_free(institution_pays_tax: bool) -> CheckedFees {
    let mut rules = testland_fees();
    rules.rules[0].free = Some(FreeAllowance {
        count: 2,
        period: Period::Month,
        institution_pays_tax,
    });
    CheckedFees::check(rules, &testland_products(), &packs(testland())).unwrap()
}

// Verifies: PRL-005.
#[test]
fn a_free_movement_shows_what_is_waived_and_how_many_are_left() {
    let packs = packs(testland());
    let quote = |fees: &CheckedFees, free_used| {
        let facts = facts("p2p_transfer");
        let request = PriceRequest {
            amount: sent("XOF", 1_000),
            facts: &facts,
            places: &nowhere(),
            free_used,
        };
        price(fees, &packs, &request).unwrap()
    };
    let fees = with_free(false);
    let first = quote(&fees, 0);
    assert_eq!(first.free.as_ref().unwrap().left, 2);
    assert_eq!(first.source_pays, units("XOF", 1_002), "only the tide tax");
    assert_eq!(first.waived[0].amount, units("XOF", 150));
    assert_eq!(first.waived[0].account, None);
    let third = quote(&fees, 2);
    assert_eq!(third.free.as_ref().unwrap().left, 0);
    assert_eq!(line(&third, "transfer_fee", Payer::Source), Some(150));
    assert!(third.waived.is_empty());
    let taxed = quote(&with_free(true), 0);
    assert_eq!(taxed.waived[0].account, Some(code("5300")));
    assert_eq!(line(&taxed, "service", Payer::Institution), Some(26));
    assert_eq!(taxed.source_pays, units("XOF", 1_002));
}

// Verifies: PRL-001.
#[test]
fn a_case_that_no_product_allows_has_no_price() {
    let (fees, packs) = checked_testland();
    let refusal =
        |movement_type, amount| calculate(&fees, &packs, movement_type, amount).unwrap_err();
    let none = PricingError::Refused(PricingRefusal::NoFeeRule);
    assert_eq!(refusal("cash_out", 100), none);
    assert_eq!(refusal("p2p_transfer", 500_001), none);
}

// Verifies: PRL-006.
#[test]
fn a_refund_gives_the_fee_back_as_the_rule_states() {
    let packs = packs(testland());
    let returned = |policy, before, now| {
        let mut rules = testland_fees();
        rules.rules[0].give_back = policy;
        let fees = CheckedFees::check(rules, &testland_products(), &packs).unwrap();
        let price = calculate(&fees, &packs, "p2p_transfer", 12_000).unwrap();
        let refund = Refund {
            before: units("XOF", before),
            now: sent("XOF", now),
        };
        let lines = give_back(&price, &refund)?;
        Ok::<_, PricingError>(
            lines
                .iter()
                .map(|line| line.amount.minor_units())
                .sum::<i64>(),
        )
    };
    assert_eq!(returned(GiveBack::Full, 0, 6_000), Ok(225));
    assert_eq!(returned(GiveBack::Full, 6_000, 6_000), Ok(0));
    assert_eq!(returned(GiveBack::None, 0, 12_000), Ok(0));
    assert_eq!(
        returned(GiveBack::Proportion, 0, 6_000),
        Ok(75 + 13 + 12 + 12)
    );
    assert_eq!(returned(GiveBack::Proportion, 0, 12_000), Ok(225));
    let refused = returned(GiveBack::Proportion, 6_000, 6_001);
    assert_eq!(refused, Err(PricingError::Request { field: "refund" }));
}

proptest! {
    // Verifies: PRL-002, PRL-003.
    #[test]
    fn the_same_input_gives_the_same_lines_and_no_unit_is_lost(
        amount in 1..500_000_i64,
        parts in 0..=1_000_000_i32,
        fixed in 0..200_i64,
    ) {
        let mut rules = testland_fees();
        rules.rules[0].charges = vec![pricing_limits::Charge {
            code: code("divided"),
            tariff: Tariff::fixed(fixed),
            payer: ChargePayer::Divided(vec![
                (Payer::Source, ppm(parts)),
                (Payer::Institution, ppm(1_000_000 - parts)),
            ]),
        }];
        let packs = packs(testland());
        let fees = CheckedFees::check(rules, &testland_products(), &packs).unwrap();
        let price = calculate(&fees, &packs, "p2p_transfer", amount).unwrap();
        prop_assert_eq!(&price, &calculate(&fees, &packs, "p2p_transfer", amount).unwrap());
        let sum = |name: &str| -> i64 {
            price.lines.iter().filter(|line| line.code == code(name)).map(|line| line.amount.minor_units()).sum()
        };
        prop_assert_eq!(sum("divided"), fixed);
        prop_assert_eq!(sum("service"), units("XOF", fixed).percentage(ppm(175_000)).unwrap().minor_units());
        let source: i64 = price.lines.iter().filter(|line| line.payer == Payer::Source).map(|line| line.amount.minor_units()).sum();
        prop_assert_eq!(price.source_pays.minor_units(), amount + source);
        prop_assert!(price.lines.iter().all(|line| line.amount.minor_units() > 0));
    }

    // Verifies: PRL-006.
    #[test]
    fn refunds_in_parts_give_back_exactly_the_fee(
        amount in 1..500_000_i64,
        cuts in proptest::collection::vec(1..100_000_i64, 1..6),
    ) {
        let packs = packs(testland());
        let mut rules = testland_fees();
        rules.rules[0].give_back = GiveBack::Proportion;
        let fees = CheckedFees::check(rules, &testland_products(), &packs).unwrap();
        let price = calculate(&fees, &packs, "p2p_transfer", amount).unwrap();
        let mut before = 0;
        let mut returned = 0;
        for part in cuts.into_iter().chain([amount]) {
            let now = part.min(amount - before);
            if now == 0 {
                break;
            }
            let refund = Refund { before: units("XOF", before), now: sent("XOF", now) };
            let lines = give_back(&price, &refund).unwrap();
            prop_assert!(lines.iter().all(|line| line.amount.minor_units() > 0));
            returned += lines.iter().map(|line| line.amount.minor_units()).sum::<i64>();
            before += now;
        }
        prop_assert_eq!(before, amount);
        prop_assert_eq!(returned, price.source_pays.minor_units() - amount);
    }

    // Verifies: PRL-009.
    #[test]
    fn a_tax_never_applies_twice(
        customer in 0..4_usize, seller in 0..4_usize, outlet in 0..4_usize, amount in 1..1_000_000_i64,
    ) {
        let names = ["XU-A", "XU-B", "XU-C", "XV"];
        let packs = union_packs();
        let charges = vec![fee("fee", Tariff::fixed(500), Payer::Source)];
        let rules = schedule(vec![rule("all", "USD", Condition::always(), charges)]);
        let products = [allowed("merchant_payment", "USD", (1, 1_000_000))];
        let fees = CheckedFees::check(rules, &products, &packs).unwrap();
        let places = Places {
            customer: Some(code(names[customer])),
            outlet: Some(code(names[outlet])),
            seller: Some(code(names[seller])),
        };
        let facts = facts("merchant_payment");
        let request = PriceRequest { amount: sent("USD", amount), facts: &facts, places: &places, free_used: 0 };
        let price = price(&fees, &packs, &request).unwrap();
        for tax in ["duty", "sales"] {
            prop_assert!(price.lines.iter().filter(|line| line.code == code(tax)).count() <= 1);
        }
        let share = [40_000, 72_500, 100_000, 180_000][seller];
        let due = units("USD", amount).percentage(ppm(share)).unwrap().minor_units();
        prop_assert_eq!(line(&price, "sales", Payer::Source).unwrap_or(0), due);
    }
}
