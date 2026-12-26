// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of fee schedules: gaps, overlaps, the law, and movements that may not cost more.

use pricing_limits::{
    Allowed, Band, BandValue, CheckedFees, CodeField, Condition, FeeMaximum, FeeSchedule, Finding,
    Payer, PlaceRules, Tariff, TariffKind, fee_list,
};
use proptest::prelude::*;

use crate::support::{
    allowed, amounts, checked_testland, code, codes, empty_place, facts, fee, finding, is, of_type,
    packs, ppm, rule, schedule, testland, testland_fees, testland_products, units,
};

fn check(
    schedule: FeeSchedule,
    products: &[Allowed],
    home: PlaceRules,
) -> Result<CheckedFees, pricing_limits::PricingFault> {
    CheckedFees::check(schedule, products, &packs(home))
}

fn flat(units: i64) -> Vec<pricing_limits::Charge> {
    vec![fee("fee", Tariff::fixed(units), Payer::Source)]
}

// Verifies: PRL-001.
// Example: PRL-001/a.
#[test]
fn bands_of_whole_birr_leave_a_gap_between_the_cents() {
    let rules = vec![
        rule("small", "ETB", amounts(0, 100_000), flat(100)),
        rule("large", "ETB", amounts(100_100, 500_000), flat(200)),
    ];
    let products = [allowed("p2p_transfer", "ETB", (0, 500_000))];
    let found = finding(check(schedule(rules), &products, empty_place()));
    let Finding::Gap(example) = &found else {
        panic!("{found}")
    };
    assert_eq!(example.amount.to_decimal_text(), "1000.50");
    assert_eq!(example.movement_type(), Some(&code("p2p_transfer")));
}

// Verifies: PRL-001.
#[test]
fn bands_inside_a_charge_have_neither_gap_nor_overlap() {
    let banded = |second_from| {
        let band = |from, to, units| Band {
            from,
            to,
            value: BandValue::Fixed(units),
        };
        let kind = TariffKind::Bands(vec![band(0, Some(1_000), 5), band(second_from, None, 9)]);
        let tariff = Tariff {
            kind,
            minimum: None,
            maximum: None,
        };
        let rules = vec![rule(
            "all",
            "XOF",
            Condition::always(),
            vec![fee("f", tariff, Payer::Source)],
        )];
        check(
            schedule(rules),
            &[allowed("p2p_transfer", "XOF", (0, 5_000))],
            empty_place(),
        )
    };
    assert!(banded(1_001).is_ok());
    let Finding::Bands { example, .. } = finding(banded(1_201)) else {
        panic!("gap")
    };
    assert_eq!(example.amount.minor_units(), 1_100);
    let Finding::Bands { example, .. } = finding(banded(1_000)) else {
        panic!("overlap")
    };
    assert_eq!(example.amount.minor_units(), 1_000);
}

// Verifies: PRL-001.
#[test]
fn a_special_case_may_stand_above_a_general_rule_but_no_other_overlap() {
    let general = || rule("general", "XOF", Condition::always(), flat(10));
    let ussd = || rule("ussd", "XOF", is(CodeField::Channel, &["ussd"]), flat(20));
    let level = || rule("level", "XOF", is(CodeField::Level, &["level1"]), flat(30));
    let products = [allowed("p2p_transfer", "XOF", (1, 1_000))];
    let good = check(schedule(vec![general(), ussd()]), &products, empty_place());
    assert!(good.is_ok());
    let found = finding(check(
        schedule(vec![general(), ussd(), level()]),
        &products,
        empty_place(),
    ));
    let Finding::Overlap { example, .. } = &found else {
        panic!("{found}")
    };
    assert_eq!(example.facts.code(CodeField::Channel), Some(&code("ussd")));
    assert_eq!(example.facts.code(CodeField::Level), Some(&code("level1")));
    let missing = finding(check(schedule(vec![ussd()]), &products, empty_place()));
    assert!(matches!(missing, Finding::Gap(_)), "{missing}");
    let twice = finding(check(
        schedule(vec![general(), general()]),
        &products,
        empty_place(),
    ));
    assert_eq!(twice, Finding::SameCode(code("general")));
}

// Verifies: PRL-001.
#[test]
fn a_rule_that_asks_for_a_fact_with_open_values_needs_one_for_all_others() {
    let product = [allowed("p2p_transfer", "XOF", (1, 10))];
    let when = || is(CodeField::Segment, &["student"]);
    let student = || rule("student", "XOF", when(), flat(0));
    let found = finding(check(schedule(vec![student()]), &product, empty_place()));
    assert!(matches!(found, Finding::Gap(_)), "{found}");
    let others = rule("others", "XOF", Condition::Not(Box::new(when())), flat(1));
    assert!(check(schedule(vec![student(), others]), &product, empty_place()).is_ok());
}

// Verifies: PRL-008.
#[test]
fn a_fee_above_the_law_is_refused_at_the_amount_where_it_passes_it() {
    let with = |tariff| {
        let when = of_type("p2p_transfer");
        let mut fees = testland_fees();
        fees.rules[0] = rule(
            "transfer",
            "XOF",
            when,
            vec![fee("transfer_fee", tariff, Payer::Source)],
        );
        check(fees, &testland_products(), testland())
    };
    assert!(with(Tariff::fixed(200)).is_ok());
    let Finding::FeeAboveLaw { fee, largest, .. } = finding(with(Tariff::fixed(201))) else {
        panic!("refused")
    };
    assert_eq!((fee, largest), (units("XOF", 201), units("XOF", 200)));
    let share = Tariff::share(ppm(10_000));
    assert!(matches!(
        finding(with(share.clone())),
        Finding::FeeAboveLaw { .. }
    ));
    assert!(
        with(Tariff {
            maximum: Some(200),
            ..share
        })
        .is_ok()
    );
}

fn union(
    order: Vec<pricing_limits::Charge>,
    instant: Vec<pricing_limits::Charge>,
) -> Result<CheckedFees, pricing_limits::PricingFault> {
    let largest = |amounts, units_of| FeeMaximum {
        movement_type: code("bank_transfer_out"),
        amounts,
        largest: units("USD", units_of),
    };
    let home = PlaceRules {
        fees_max: vec![
            largest((0, 100_000), 1_000),
            largest((100_001, i64::MAX), 2_000),
        ],
        fees_not_above: vec![(code("instant_out"), code("bank_transfer_out"))],
        ..empty_place()
    };
    let rules = vec![
        rule("ordinary", "USD", of_type("bank_transfer_out"), order),
        rule("instant", "USD", of_type("instant_out"), instant),
    ];
    let products = [
        allowed("bank_transfer_out", "USD", (1, 10_000_000)),
        allowed("instant_out", "USD", (1, 10_000_000)),
    ];
    check(schedule(rules), &products, home)
}

/// 10.00 up to 1,000.00 and 20.00 above, as the law of Unionland allows.
fn lawful() -> Vec<pricing_limits::Charge> {
    let band = |from, to, units| Band {
        from,
        to,
        value: BandValue::Fixed(units),
    };
    let kind = TariffKind::Bands(vec![
        band(0, Some(100_000), 1_000),
        band(100_001, None, 2_000),
    ]);
    vec![fee(
        "f",
        Tariff {
            kind,
            minimum: None,
            maximum: None,
        },
        Payer::Source,
    )]
}

// Verifies: PRL-009.
#[test]
fn an_instant_payment_may_not_cost_more_than_an_ordinary_one() {
    assert!(union(lawful(), flat(1_000)).is_ok());
    let found = finding(union(lawful(), flat(2_000)));
    let Finding::FeeAboveOther {
        example,
        fee,
        other,
        other_fee,
    } = &found
    else {
        panic!("{found}")
    };
    assert!(example.amount.minor_units() <= 100_000);
    assert_eq!(
        (*fee, *other_fee),
        (units("USD", 2_000), units("USD", 1_000))
    );
    assert_eq!(*other, code("bank_transfer_out"));
}

// Verifies: PRL-052.
#[test]
fn an_increase_is_found_wherever_it_hides() {
    let packs = packs(testland());
    let with = |tariff| {
        let mut fees = testland_fees();
        fees.rules[1].charges = vec![fee("merchant_fee", tariff, Payer::Receiver)];
        CheckedFees::check(fees, &testland_products(), &packs).unwrap()
    };
    let before = with(Tariff::share(ppm(10_000)));
    let same = with(Tariff::share(ppm(10_000)));
    assert_eq!(same.first_increase(&before), Ok(None));
    assert_eq!(
        with(Tariff::share(ppm(9_999))).first_increase(&before),
        Ok(None)
    );
    let minimum = Tariff {
        minimum: Some(1),
        ..Tariff::share(ppm(10_000))
    };
    let example = with(minimum).first_increase(&before).unwrap().unwrap();
    assert!(example.amount.minor_units() <= 50);
}

// Verifies: PRL-007.
#[test]
fn the_public_list_shows_every_rule_charge_and_tax_in_every_language() {
    let (fees, packs) = checked_testland();
    let languages = codes(&["ar-x-testland", "de-x-testland"]);
    let list = fee_list(&fees, &packs, languages.clone()).unwrap();
    assert_eq!(list.languages, languages);
    assert_eq!(list.version, 1);
    let shown: Vec<_> = list
        .entries
        .iter()
        .map(|entry| entry.charges.clone())
        .collect();
    let real: Vec<_> = testland_fees()
        .rules
        .into_iter()
        .map(|rule| rule.charges)
        .collect();
    assert_eq!(shown, real);
    assert_eq!(list.taxes.len(), 3);
    assert!(fee_list(&fees, &packs, codes(&[])).is_err());
}

fn any_tariff() -> impl Strategy<Value = Tariff> {
    let share = prop_oneof![0..50_000_i32, Just(10_000), Just(2_500)];
    let kind = prop_oneof![
        (0..300_i64).prop_map(TariffKind::Fixed),
        share.prop_map(|parts| TariffKind::Share(ppm(parts))),
        (1..2_000_i64, 0..300_i64, 0..50_000_i32).prop_map(|(cut, units, parts)| {
            TariffKind::Bands(vec![
                Band {
                    from: 0,
                    to: Some(cut),
                    value: BandValue::Fixed(units),
                },
                Band {
                    from: cut + 1,
                    to: None,
                    value: BandValue::Share(ppm(parts)),
                },
            ])
        }),
    ];
    (
        kind,
        proptest::option::of(0..20_i64),
        proptest::option::of(20..400_i64),
    )
        .prop_map(|(kind, minimum, maximum)| Tariff {
            kind,
            minimum,
            maximum,
        })
}

proptest! {
    // Verifies: PRL-009, PRL-052.
    #[test]
    fn the_comparison_agrees_with_trying_every_amount(one in any_tariff(), other in any_tariff()) {
        const LARGEST: i64 = 3_000;
        let products = [allowed("p2p_transfer", "XOF", (1, LARGEST))];
        let with = |tariff: &Tariff| {
            let charges = vec![fee("f", tariff.clone(), Payer::Source)];
            check(schedule(vec![rule("all", "XOF", Condition::always(), charges)]), &products, empty_place()).unwrap()
        };
        let cost = |tariff: &Tariff, amount| tariff.value(units("XOF", amount)).unwrap().minor_units();
        let dearer = (1..=LARGEST).find(|amount| cost(&one, *amount) > cost(&other, *amount));
        let found = with(&one).first_increase(&with(&other)).unwrap();
        prop_assert_eq!(found.is_some(), dearer.is_some());
        if let Some(example) = found {
            let amount = example.amount.minor_units();
            prop_assert!(cost(&one, amount) > cost(&other, amount));
        }
    }

    // Verifies: PRL-001.
    #[test]
    fn bands_are_accepted_exactly_if_every_amount_has_one_rule(
        cuts in proptest::collection::vec((0..60_i64, 0..60_i64), 1..5),
        probe in 0..60_i64,
    ) {
        let rules: Vec<_> = cuts
            .iter()
            .enumerate()
            .map(|(place, (from, length))| {
                rule(&format!("r{place}"), "XOF", amounts(*from, from + length), flat(1))
            })
            .collect();
        let holding = |amount: i64| {
            cuts.iter().filter(|(from, length)| (*from..=from + length).contains(&amount)).count()
        };
        let products = [allowed("p2p_transfer", "XOF", (0, 59))];
        match check(schedule(rules), &products, empty_place()) {
            Ok(checked) => {
                prop_assert!((0..60).all(|amount| holding(amount) >= 1));
                let price = pricing_limits::price(&checked, &packs(empty_place()), &pricing_limits::PriceRequest {
                    amount: units("XOF", probe.max(2)).require_positive().unwrap(),
                    facts: &facts("p2p_transfer"),
                    places: &pricing_limits::Places::default(),
                    free_used: 0,
                });
                prop_assert!(price.is_ok());
            }
            Err(error) => match finding::<()>(Err(error)) {
                Finding::Gap(example) => prop_assert_eq!(holding(example.amount.minor_units()), 0),
                Finding::Overlap { example, .. } => {
                    prop_assert!(holding(example.amount.minor_units()) >= 2);
                }
                other => prop_assert!(false, "{}", other),
            },
        }
    }
}

// Verifies: PRL-052.
#[test]
fn a_fee_increase_without_the_notice_of_every_place_is_refused() {
    let mut asking = testland();
    asking.increase_notice_days = 30;
    let packs = packs(asking);
    let day = 86_400_000;
    let with = |share, start: i64| {
        let mut fees = testland_fees();
        fees.effective_from = kit_ids::Instant::from_unix_millis(start).unwrap();
        fees.rules[1].charges = vec![fee(
            "merchant_fee",
            Tariff::share(ppm(share)),
            Payer::Receiver,
        )];
        CheckedFees::check(fees, &testland_products(), &packs).unwrap()
    };
    let known = kit_ids::Instant::from_unix_millis(100 * day).unwrap();
    let before = with(10_000, 0);
    let early = with(10_001, 130 * day - 1).check_notice(&before, &packs, known);
    assert!(
        matches!(early, Err(Finding::NoticeTooShort { days: 30, .. })),
        "{early:?}"
    );
    assert_eq!(
        with(10_001, 130 * day).check_notice(&before, &packs, known),
        Ok(())
    );
    assert_eq!(
        with(9_999, 101 * day).check_notice(&before, &packs, known),
        Ok(())
    );
}

// Verifies: PRL-052.
#[test]
fn a_charge_moved_to_another_payer_or_a_new_one_is_a_rise() {
    let packs = packs(testland());
    let with = |charges| {
        let mut fees = testland_fees();
        fees.rules[1].charges = charges;
        CheckedFees::check(fees, &testland_products(), &packs).unwrap()
    };
    let at_merchant = |units| fee("merchant_fee", Tariff::fixed(units), Payer::Receiver);
    let before = with(vec![at_merchant(100)]);
    // The total is the same or lower, but somebody pays something that he did not pay.
    for after in [
        vec![fee("merchant_fee", Tariff::fixed(100), Payer::Source)],
        vec![
            at_merchant(50),
            fee("new_fee", Tariff::fixed(10), Payer::Receiver),
        ],
    ] {
        assert!(with(after).first_charge_rise(&before).unwrap().is_some());
    }
    assert_eq!(
        with(vec![at_merchant(99)]).first_charge_rise(&before),
        Ok(None)
    );
}
