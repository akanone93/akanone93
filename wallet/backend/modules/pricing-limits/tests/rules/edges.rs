// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The exact edges of hours, tariffs, limits and shares: one unit or one minute to each side.
//! Each of these was a change of the source that no other test had found (testing.md §7).

use std::collections::BTreeSet;

use pricing_limits::{
    Allowed, Band, BandValue, Calendar, Charge, ChargePayer, CheckedFees, CodeField, Condition,
    CounterBook, DayWindow, Effect, Facts, FeeMaximum, Finding, FreeAllowance, Group, Limit,
    LimitHours, LimitRules, Measure, MidRate, NumberField, Owner, Payer, Period, PlaceMark,
    PlaceRules, PricingFault, PricingRefusal, Reached, ReferenceRates, Scope, Side, Tariff,
    TariffKind, Truth, exchange,
};

use crate::support::{
    allowed, amounts, at, code, codes, currency, empty_place, facts, fee, finding, is, limit,
    limit_set, movement, of_type, packs, ppm, rule, schedule, sent, units,
};

const NOON: &str = "2027-01-10T12:00:00.000Z";

fn window(from: u16, to: u16) -> DayWindow {
    DayWindow::new(from, to).unwrap()
}

/// The window that is open at this hour of the clock of the place, by its end.
fn open(hours: DayWindow, time: &str) -> Option<String> {
    let zone = pricing_limits::LocalZone::with_rule("<+00>0").unwrap();
    let end = hours.end_of(&zone, at(&format!("2027-01-10T{time}:00.000Z")));
    end.unwrap().map(|end| end.to_string())
}

#[test]
fn a_window_begins_at_its_first_minute_and_ends_before_its_last() {
    let day = window(480, 1_020);
    assert_eq!(day.minutes(), (480, 1_020));
    let end = Some("2027-01-10T17:00:00.000Z".to_owned());
    assert_eq!(open(day, "07:59"), None);
    assert_eq!(open(day, "08:00"), end);
    assert_eq!(open(day, "16:59"), end);
    assert_eq!(open(day, "17:00"), None);
    // Over midnight: the end lies on the next day before midnight and on the same one after it.
    let night = window(1_200, 360);
    assert_eq!(open(night, "19:59"), None);
    let next = Some("2027-01-11T06:00:00.000Z".to_owned());
    assert_eq!(open(night, "20:00"), next);
    let same = Some("2027-01-10T06:00:00.000Z".to_owned());
    assert_eq!(open(night, "05:59"), same);
    assert_eq!(open(night, "06:00"), None);
    assert!(DayWindow::new(60, 60).is_err() && DayWindow::new(0, 1_440).is_err());
}

#[test]
fn a_window_includes_exactly_what_lies_inside() {
    let night = window(1_200, 360);
    for (from, to, inside) in [
        (1_200, 360, true),
        (1_260, 300, true),
        (0, 360, true),
        (1_199, 360, false),
        (1_200, 361, false),
        (600, 660, false),
        (300, 1_260, false),
    ] {
        assert_eq!(night.includes(window(from, to)), inside, "{from} {to}");
    }
}

#[test]
fn rolling_periods_and_the_names_of_all_periods_are_fixed() {
    assert_eq!(Period::Rolling24h.rolling_millis(), Some(86_400_000));
    assert_eq!(Period::Rolling30d.rolling_millis(), Some(2_592_000_000));
    assert_eq!(Period::Month.rolling_millis(), None);
    let names = [
        (Period::Movement, "movement"),
        (Period::Day, "day"),
        (Period::Rolling30d, "rolling_30d"),
        (Period::Always, "always"),
    ];
    for (period, name) in names {
        assert_eq!(period.as_str(), name);
    }
    assert_eq!(Measure::Receivers.as_str(), "receivers");
    assert_eq!(Measure::Amount.as_str(), "amount");
    assert_eq!(Scope::Party.as_str(), "party");
    assert_ne!(Scope::Wallet.as_str(), Scope::Party.as_str());
}

#[test]
fn a_week_begins_on_the_day_of_the_setting() {
    let zone = || pricing_limits::LocalZone::with_rule("<+00>0").unwrap();
    // The tenth of January 2027 is a Sunday.
    for (day, end) in [
        (None, "2027-01-11"),
        (Some("sunday"), "2027-01-17"),
        (Some("tuesday"), "2027-01-12"),
    ] {
        let calendar = Calendar::from_setting(zone(), day).unwrap();
        let found = calendar.end_of(Period::Week, at(NOON)).unwrap().unwrap();
        assert!(found.to_string().starts_with(end), "{day:?} {found}");
    }
    assert!(Calendar::from_setting(zone(), Some("Monday")).is_err());
}

fn banded(bands: &[(i64, Option<i64>, i64)]) -> Tariff {
    let band = |(from, to, units): &(i64, Option<i64>, i64)| Band {
        from: *from,
        to: *to,
        value: BandValue::Fixed(*units),
    };
    Tariff {
        kind: TariffKind::Bands(bands.iter().map(band).collect()),
        minimum: None,
        maximum: None,
    }
}

fn checked(charges: Vec<Charge>, home: PlaceRules) -> Result<CheckedFees, PricingFault> {
    let rules = vec![rule("all", "XOF", Condition::always(), charges)];
    let products = [allowed("p2p_transfer", "XOF", (0, 5_000))];
    CheckedFees::check(schedule(rules), &products, &packs(home))
}

fn accepted(tariff: Tariff) -> bool {
    checked(vec![fee("f", tariff, Payer::Source)], empty_place()).is_ok()
}

#[test]
fn no_tariff_has_a_value_below_zero_or_a_maximum_below_its_minimum() {
    let between = |minimum, maximum| Tariff {
        minimum,
        maximum,
        ..Tariff::share(ppm(10_000))
    };
    assert!(accepted(Tariff::fixed(0)) && !accepted(Tariff::fixed(-1)));
    assert!(accepted(between(Some(0), Some(0))) && accepted(between(Some(5), Some(5))));
    assert!(!accepted(between(Some(5), Some(4))));
    assert!(!accepted(between(Some(-1), None)));
    assert!(!accepted(between(None, Some(-1))));
    assert!(accepted(banded(&[(0, None, 0)])) && !accepted(banded(&[(0, None, -1)])));
    assert!(!accepted(banded(&[(-1, None, 1)])));
}

// Verifies: PRL-001.
#[test]
fn bands_may_be_one_amount_wide_but_neither_turned_nor_shared() {
    assert!(accepted(banded(&[
        (0, Some(0), 1),
        (1, Some(1), 2),
        (2, None, 3)
    ])));
    assert!(!accepted(banded(&[(0, Some(10), 1), (10, None, 2)])));
    assert!(!accepted(banded(&[(0, Some(10), 1), (12, None, 2)])));
    assert!(!accepted(banded(&[
        (0, Some(10), 1),
        (11, Some(9), 5),
        (11, None, 2)
    ])));
}

fn divided(parts: &[(Payer, i32)]) -> Charge {
    let parts = parts.iter().map(|(payer, share)| (*payer, ppm(*share)));
    Charge {
        code: code("f"),
        tariff: Tariff::fixed(300),
        payer: ChargePayer::Divided(parts.collect()),
    }
}

/// At most 200 for a transfer up to 1,000, and 400 above it.
fn lawful() -> PlaceRules {
    let largest = |amounts, most| FeeMaximum {
        movement_type: code("p2p_transfer"),
        amounts,
        largest: units("XOF", most),
    };
    PlaceRules {
        fees_max: vec![largest((0, 1_000), 200), largest((1_001, i64::MAX), 400)],
        ..empty_place()
    }
}

#[test]
fn the_law_counts_what_people_pay_and_nothing_that_the_institution_pays() {
    let above = |charge| {
        let refused = checked(vec![charge], lawful());
        matches!(refused, Err(PricingFault::Refused(PricingRefusal::RuleSetInvalid(found)))
            if matches!(*found, Finding::FeeAboveLaw { .. }))
    };
    let half = [(Payer::Source, 500_000), (Payer::Institution, 500_000)];
    assert!(above(divided(&half)));
    assert!(above(divided(&[(Payer::Receiver, 1_000_000)])));
    assert!(!above(divided(&[(Payer::Institution, 1_000_000)])));
    let none = [(Payer::Source, 0), (Payer::Institution, 1_000_000)];
    assert!(!above(divided(&none)));
    assert!(!above(fee("f", Tariff::fixed(300), Payer::Institution)));
    assert!(above(fee("f", Tariff::fixed(300), Payer::Receiver)));
    // The edge between the two bands of the law belongs to the first one.
    let to = |edge| banded(&[(0, Some(edge), 200), (edge + 1, None, 400)]);
    assert!(!above(fee("f", to(1_000), Payer::Source)));
    assert!(above(fee("f", to(999), Payer::Source)));
}

#[test]
fn a_charge_has_one_name_and_its_parts_are_the_whole_of_different_payers() {
    let refused = |charges| finding(checked(charges, empty_place()));
    let same = || fee("f", Tariff::fixed(1), Payer::Source);
    assert_eq!(refused(vec![same(), same()]), Finding::SameCode(code("f")));
    let wrong = Finding::Value(code("all"));
    assert_eq!(refused(vec![divided(&[(Payer::Source, 999_999)])]), wrong);
    let twice = [(Payer::Source, 500_000), (Payer::Source, 500_000)];
    assert_eq!(refused(vec![divided(&twice)]), wrong);
}

#[test]
fn two_schedules_are_equal_only_with_the_same_rules_and_products() {
    let of = |units, most| {
        let charges = vec![fee("f", Tariff::fixed(units), Payer::Source)];
        let rules = vec![rule("all", "XOF", Condition::always(), charges)];
        let products = [allowed("p2p_transfer", "XOF", (0, most))];
        CheckedFees::check(schedule(rules), &products, &packs(empty_place())).unwrap()
    };
    assert_eq!(of(1, 10), of(1, 10));
    assert_ne!(of(1, 10), of(2, 10));
    assert_ne!(of(1, 10), of(1, 11));
}

#[test]
fn a_product_without_a_channel_a_role_a_level_or_an_amount_allows_nothing() {
    let whole = || allowed("p2p_transfer", "XOF", (1, 1));
    let of = |product: Allowed| {
        CheckedFees::check(schedule(Vec::new()), &[product], &packs(empty_place())).is_ok()
    };
    // Without any rule only an empty product passes.
    assert!(!of(whole()));
    let none = BTreeSet::new;
    assert!(of(Allowed {
        channels: none(),
        ..whole()
    }));
    assert!(of(Allowed {
        roles: none(),
        ..whole()
    }));
    assert!(of(Allowed {
        levels: none(),
        ..whole()
    }));
    assert!(of(Allowed {
        amounts: (2, 1),
        ..whole()
    }));
}

fn is_accepted(limit: Limit) -> bool {
    let set = limit_set(vec![limit]);
    let home = empty_place();
    let calendar = Calendar::new(home.zone.clone(), 1).unwrap();
    let products = [allowed("p2p_transfer", "XOF", (1, 1_000))];
    LimitRules::check(set, &products, packs(home), calendar).is_ok()
}

#[test]
fn a_minimum_belongs_to_one_payment_and_is_never_above_the_maximum() {
    let payment = |minimum, maximum| Limit {
        minimum: Some(minimum),
        maximum,
        ..limit("pay", Period::Movement, 0)
    };
    assert!(is_accepted(payment(0, Some(0))) && is_accepted(payment(10, Some(10))));
    assert!(is_accepted(payment(10, None)));
    assert!(!is_accepted(payment(-1, Some(10))) && !is_accepted(payment(11, Some(10))));
    assert!(!is_accepted(limit("pay", Period::Movement, -1)));
    let of_day = Limit {
        period: Period::Day,
        ..payment(1, Some(10))
    };
    assert!(!is_accepted(of_day));
    let count = |period, minimum| Limit {
        measure: Measure::Count,
        currency: None,
        minimum,
        ..limit("count", period, 3)
    };
    assert!(is_accepted(count(Period::Day, None)));
    assert!(!is_accepted(count(Period::Day, Some(1))));
    assert!(
        !is_accepted(count(Period::Movement, None)) && !is_accepted(count(Period::Always, None))
    );
}

#[test]
fn a_balance_belongs_to_the_wallet_of_the_receiver_without_an_end() {
    let balance = |period, scope, side| Limit {
        measure: Measure::Balance,
        scope,
        side,
        ..limit("balance", period, 10)
    };
    let (always, day) = (Period::Always, Period::Day);
    assert!(is_accepted(balance(always, Scope::Wallet, Side::Receiver)));
    assert!(!is_accepted(balance(day, Scope::Wallet, Side::Receiver)));
    assert!(!is_accepted(balance(always, Scope::Party, Side::Receiver)));
    assert!(!is_accepted(balance(always, Scope::Wallet, Side::Source)));
    let without = Limit {
        currency: None,
        ..limit("amount", day, 10)
    };
    assert!(!is_accepted(without) && !is_accepted(limit("a:b", day, 10)));
}

#[test]
fn hours_belong_to_a_day_or_a_payment_and_all_choices_end_together() {
    let hours = |period, choice| Limit {
        hours: Some(LimitHours {
            hours: window(1_200, 360),
            choices: vec![choice],
        }),
        ..limit("night", period, 10)
    };
    assert!(is_accepted(hours(Period::Day, window(1_260, 360))));
    assert!(is_accepted(hours(Period::Movement, window(1_260, 360))));
    assert!(!is_accepted(hours(Period::Day, window(1_200, 300))));
    assert!(!is_accepted(hours(Period::Week, window(1_260, 360))));
}

#[test]
fn limits_and_groups_have_one_name_each_and_a_pack_holds_only_its_own() {
    let day = || limit("day", Period::Day, 10);
    let check = |limits, groups: &[&str], home: PlaceRules| {
        let mut set = limit_set(limits);
        let group = |name: &&str| Group {
            code: code(name),
            movement_types: None,
        };
        set.own_groups = groups.iter().map(group).collect();
        let calendar = Calendar::new(home.zone.clone(), 1).unwrap();
        let products = [allowed("p2p_transfer", "XOF", (1, 1_000))];
        LimitRules::check(set, &products, packs(home), calendar).map(drop)
    };
    let of_pack = |owner, maximum| PlaceRules {
        limits: vec![(
            PlaceMark::Home,
            Limit {
                owner,
                ..limit("law", Period::Year, maximum)
            },
        )],
        ..empty_place()
    };
    let same = finding(check(vec![day(), day()], &[], empty_place()));
    assert_eq!(same, Finding::SameCode(code("day")));
    let same = finding(check(Vec::new(), &["g", "g"], empty_place()));
    assert_eq!(same, Finding::SameCode(code("g")));
    assert!(check(vec![day()], &["g", "h"], of_pack(Owner::Country, 1)).is_ok());
    for wrong in [of_pack(Owner::Product, 1), of_pack(Owner::Country, -1)] {
        let found = finding(check(Vec::new(), &[], wrong));
        assert_eq!(found, Finding::Value(code("law")));
    }
    let name = vec![limit("law", Period::Day, 10)];
    let found = finding(check(name, &[], of_pack(Owner::Country, 1)));
    assert_eq!(found, Finding::SameCode(code("law")));
}

#[test]
fn a_group_counts_its_own_types_and_a_group_without_types_all_of_them() {
    let group = |types: Option<&[&str]>| Group {
        code: code("g"),
        movement_types: types.map(codes),
    };
    let (own, all) = (group(Some(&["cash_in"])), group(None));
    assert!(own.counts(&code("cash_in")) && !own.counts(&code("cash_out")));
    assert!(all.counts(&code("cash_out")));
}

#[test]
fn a_payment_below_the_minimum_hears_the_smallest_amount_that_every_minimum_allows() {
    let minimum = |name, side, minimum| Limit {
        minimum: Some(minimum),
        maximum: None,
        side,
        ..limit(name, Period::Movement, 0)
    };
    let take = |limits: Vec<Limit>, amount, approves| {
        let request = pricing_limits::LimitRequest {
            receiver_approves: approves,
            ..movement("p2p_transfer", units("XOF", amount), NOON)
        };
        let rules = crate::support::rules(limits, empty_place());
        let rates = ReferenceRates::default();
        let none = pricing_limits::Personal::default();
        let taken = CounterBook::default().take(&rules, &rates, &request, [&none, &none], None);
        taken.and_then(pricing_limits::Verdict::into_result)
    };
    let below = |amount| {
        let smallest = units("XOF", amount);
        PricingFault::from(PricingRefusal::BelowMinimum { smallest })
    };
    let own = || {
        vec![
            minimum("a", Side::Source, 50),
            minimum("b", Side::Source, 80),
        ]
    };
    assert_eq!(take(own(), 79, false), Err(below(80)));
    assert_eq!(take(own(), 80, false), Ok(Vec::new()));
    // The sender hears nothing about the minimum of the receiver, who hears it himself.
    let theirs = || vec![minimum("c", Side::Receiver, 90)];
    let Err(PricingFault::Refused(PricingRefusal::Limit(refusal))) = take(theirs(), 89, false)
    else {
        panic!("no refusal")
    };
    assert_eq!(refusal.reached, Reached::Receiver);
    assert_eq!(take(theirs(), 89, true), Err(below(90)));
    assert_eq!(take(theirs(), 90, false), Ok(Vec::new()));
}

#[test]
fn what_a_payment_still_needs_is_told_and_is_no_refusal() {
    let demand = Limit {
        effect: Effect::ApproveMore,
        ..limit("large", Period::Movement, 100)
    };
    let rules = crate::support::rules(vec![demand], empty_place());
    let none = pricing_limits::Personal::default();
    let request = movement("p2p_transfer", units("XOF", 101), NOON);
    let rates = ReferenceRates::default();
    let taken = CounterBook::default().take(&rules, &rates, &request, [&none, &none], None);
    let demands = taken.unwrap().into_result().unwrap();
    assert_eq!(demands.len(), 1);
    assert_eq!(demands[0].effect, Effect::ApproveMore);
}

// Verifies: PRL-035.
#[test]
fn the_rate_of_exactly_this_pair_is_used_in_both_directions() {
    let mid = |base, quote, value| MidRate::parse(currency(base), currency(quote), value).unwrap();
    let rates = ReferenceRates::new(vec![
        mid("USD", "KWD", "0.5"),
        mid("EUR", "XOF", "650"),
        mid("USD", "XOF", "600"),
    ]);
    let value = |from: &str, amount, to: &str| rates.value_in(units(from, amount), currency(to));
    assert_eq!(value("USD", 100, "XOF"), Ok(units("XOF", 600)));
    assert_eq!(value("XOF", 600, "USD"), Ok(units("USD", 100)));
    assert_eq!(value("EUR", 100, "XOF"), Ok(units("XOF", 650)));
    let none = PricingFault::from(PricingRefusal::RateNotAvailable);
    assert_eq!(value("EUR", 100, "USD"), Err(none));
    assert_eq!(mid("USD", "KWD", "0.50").value_text(), "0.5");
}

#[test]
fn a_margin_of_everything_gives_nothing_and_one_part_less_gives_something() {
    let end = at(NOON);
    let quote = |parts, amount| {
        let mid = MidRate::parse(currency("USD"), currency("XOF"), "1000000").unwrap();
        exchange(mid, ppm(parts), sent("USD", amount), end)
    };
    assert!(quote(1_000_000, 100).is_err());
    assert_eq!(quote(999_999, 100).unwrap().received, units("XOF", 1));
    assert!(quote(999_999, 99).is_err());
}

#[test]
fn fewer_free_movements_or_another_period_cost_more() {
    let of = |free: Option<(u32, Period)>| {
        let mut one = rule(
            "transfer",
            "XOF",
            of_type("p2p_transfer"),
            vec![fee("f", Tariff::fixed(10), Payer::Source)],
        );
        one.free = free.map(|(count, period)| FreeAllowance {
            count,
            period,
            institution_pays_tax: true,
        });
        let products = [allowed("p2p_transfer", "XOF", (1, 1_000))];
        CheckedFees::check(schedule(vec![one]), &products, &packs(empty_place())).unwrap()
    };
    let rises = |new, old| of(new).first_charge_rise(&of(old)).unwrap().is_some();
    let (day, month) = (Period::Day, Period::Month);
    assert!(!rises(Some((3, month)), Some((3, month))));
    assert!(!rises(Some((4, month)), Some((3, month))));
    assert!(rises(Some((2, month)), Some((3, month))));
    assert!(rises(None, Some((1, month))));
    assert!(rises(Some((3, day)), Some((3, month))));
    assert!(!rises(Some((1, day)), None));
}

#[test]
fn what_is_not_known_is_neither_yes_nor_no() {
    let known = facts("cash_in").with_number(NumberField::Amount, 5);
    let (yes, no) = (of_type("cash_in"), of_type("cash_out"));
    let unknown = || is(CodeField::Assurance, &["AL2"]);
    let of = |condition: Condition| condition.holds(&known);
    let both = |a: &Condition, b: Condition| of(Condition::All(vec![a.clone(), b]));
    let any = |a: &Condition, b: Condition| of(Condition::Any(vec![a.clone(), b]));
    assert_eq!(of(unknown()), Truth::Unknown);
    assert_eq!(
        (both(&yes, unknown()), both(&no, unknown())),
        (Truth::Unknown, Truth::No)
    );
    assert_eq!(
        (both(&yes, yes.clone()), both(&yes, no.clone())),
        (Truth::Yes, Truth::No)
    );
    assert_eq!(
        (any(&yes, unknown()), any(&no, unknown())),
        (Truth::Yes, Truth::Unknown)
    );
    assert_eq!(
        (any(&no, yes.clone()), any(&no, no.clone())),
        (Truth::Yes, Truth::No)
    );
    let first = Condition::All(vec![unknown(), no.clone()]);
    assert_eq!(of(first), Truth::No);
    assert_eq!(of(Condition::Any(vec![unknown(), yes])), Truth::Yes);
    assert_eq!(of(Condition::Not(Box::new(unknown()))), Truth::Unknown);
    assert_eq!(
        (of(amounts(5, 5)), of(amounts(6, 9))),
        (Truth::Yes, Truth::No)
    );
    assert_eq!(Facts::default().codes().count(), 0);
}
