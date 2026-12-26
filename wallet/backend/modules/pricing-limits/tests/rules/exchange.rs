// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exchange: what a quote shows, and that changing money forth and back never gives a gain.

use pricing_limits::{
    CheckedMargins, CodeField, Condition, Finding, MarginRule, MarginSet, MidRate, PricingFault,
    PricingRefusal, exchange,
};
use proptest::prelude::*;

use crate::support::{allowed, amounts, at, code, currency, facts, finding, ppm, sent, units};

fn mid(base: &str, quote: &str, value: &str) -> MidRate {
    MidRate::parse(currency(base), currency(quote), value).unwrap()
}

// Verifies: PRL-020.
#[test]
fn a_quote_shows_rate_margin_and_received_amount_and_names_its_end() {
    let end = at("2027-01-01T00:05:00.000Z");
    let quote = exchange(
        mid("USD", "ETB", "57.1"),
        ppm(20_000),
        sent("USD", 10_000),
        end,
    )
    .unwrap();
    assert_eq!(quote.rate.value_text(), "55.958");
    assert_eq!(quote.rate.valid_until(), end);
    assert_eq!(quote.received, units("ETB", 559_580));
    assert_eq!(quote.margin, units("ETB", 11_420));
    let back = exchange(mid("USD", "ETB", "57.1"), ppm(0), sent("ETB", 571_000), end).unwrap();
    assert_eq!(
        (back.rate.base(), back.rate.quote()),
        (currency("ETB"), currency("USD"))
    );
    assert_eq!(
        back.received,
        units("USD", 9_999),
        "the rate itself is rounded down"
    );
}

// XT-01: 0 and 3 decimals.
// Verifies: PRL-020.
#[test]
fn currencies_without_decimals_and_with_three_are_changed() {
    let end = at("2027-01-01T00:05:00.000Z");
    let rate = mid("KWD", "XOF", "1900.5");
    let quote = exchange(rate, ppm(0), sent("KWD", 1_500), end).unwrap();
    assert_eq!(quote.received, units("XOF", 2_850));
    assert_eq!(
        rate.value_of(units("XOF", 19_005)).unwrap(),
        units("KWD", 10_000)
    );
    let smallest = exchange(rate, ppm(0), sent("KWD", 1), end).unwrap();
    assert_eq!(smallest.received, units("XOF", 1));
}

// Verifies: PRL-020.
#[test]
fn an_exchange_that_would_give_nothing_is_refused() {
    let end = at("2027-01-01T00:05:00.000Z");
    let refused = exchange(mid("KWD", "XOF", "900"), ppm(0), sent("KWD", 1), end);
    assert_eq!(
        refused,
        Err(PricingFault::Refused(PricingRefusal::RateNotAvailable))
    );
    let other = exchange(mid("KWD", "XOF", "900"), ppm(0), sent("USD", 1), end);
    assert!(matches!(other, Err(PricingFault::Money(_))));
}

fn margin(name: &str, when: Condition, parts: i32) -> MarginRule {
    MarginRule {
        code: code(name),
        from: currency("USD"),
        to: currency("ETB"),
        when,
        margin: ppm(parts),
    }
}

fn margins(rules: Vec<MarginRule>) -> Result<CheckedMargins, PricingFault> {
    let set = MarginSet {
        code: code("rates"),
        version: 1,
        effective_from: at("2027-01-01T00:00:00.000Z"),
        rules,
    };
    let mut product = allowed("exchange", "USD", (1, 1_000_000));
    product.received_currency = Some(currency("ETB"));
    CheckedMargins::check(set, &[product])
}

// Verifies: PRL-020.
#[test]
fn the_margin_follows_segment_and_amount_and_has_no_gap() {
    let student = Condition::Is(CodeField::Segment, [code("student")].into());
    let checked = margins(vec![
        margin("small", amounts(1, 10_000), 20_000),
        margin("large", amounts(10_001, 1_000_000), 10_000),
    ])
    .unwrap();
    let of = |amount| checked.margin(sent("USD", amount), currency("ETB"), &facts("exchange"));
    assert_eq!((of(10_000), of(10_001)), (Ok(ppm(20_000)), Ok(ppm(10_000))));
    let gap = finding(margins(vec![margin("student", student, 0)]).map(|_| ()));
    assert!(matches!(gap, Finding::Gap(_)), "{gap}");
    let all = finding(margins(vec![margin("all", Condition::always(), 1_000_000)]).map(|_| ()));
    assert_eq!(all, Finding::Value(code("all")));
}

proptest! {
    // Verifies: PRL-022.
    #[test]
    fn changing_forth_and_back_never_gives_a_gain(
        whole in 0..100_000_u32,
        decimals in 0..1_000_000_000_000_u64,
        amount in 1..1_000_000_000_i64,
        there in 0..50_000_i32,
        back in 0..50_000_i32,
        from_base in any::<bool>(),
        pair in 0..3_usize,
    ) {
        prop_assume!(whole > 0 || decimals > 0);
        let (base, quote) = [("USD", "ETB"), ("KWD", "XOF"), ("XOF", "KWD")][pair];
        let rate = mid(base, quote, &format!("{whole}.{decimals:012}"));
        let end = at("2027-01-01T00:05:00.000Z");
        let given = sent(if from_base { base } else { quote }, amount);
        if let Ok(first) = exchange(rate, ppm(there), given, end) {
            prop_assert!(first.margin.minor_units() >= 0);
            let changed = first.received.require_positive().unwrap();
            if let Ok(second) = exchange(rate, ppm(back), changed, end) {
                prop_assert!(second.received.minor_units() <= amount);
            }
        }
    }
}

// Verifies: PRL-052.
#[test]
fn a_higher_margin_is_a_rise_and_a_lower_one_is_not() {
    let mut exchange = crate::support::allowed("p2p_transfer", "XOF", (1, 1_000_000));
    exchange.received_currency = Some(crate::support::currency("KWD"));
    let allowed = [exchange];
    let with = |margin: u32| {
        let document = serde_json::json!({
            "code": "standard", "version": 1, "effectiveFrom": "2027-01-01T00:00:00.000Z",
            "rules": [{"code": "a", "from": "XOF", "to": "KWD", "when": [], "margin": margin}],
        });
        let set = pricing_limits::rates(&document).unwrap();
        pricing_limits::CheckedMargins::check(set, &allowed).unwrap()
    };
    assert_eq!(with(11).rises(&with(10), &allowed), Ok(true));
    assert_eq!(with(10).rises(&with(10), &allowed), Ok(false));
    assert_eq!(with(9).rises(&with(10), &allowed), Ok(false));
}
