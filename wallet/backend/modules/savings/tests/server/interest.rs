// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Interest: examples, edges and random cases against a second, simple calculation.

use jiff::civil::{Date, date};
use savings::{DayCount, Posting, ProductTerms, Tier, accrue, decimal_text, posting, terms_on};

fn tier(from: i64, to: Option<i64>, rate_ppm: i32) -> Tier {
    Tier {
        code: "t".to_owned(),
        from,
        to,
        rate_ppm,
    }
}

fn terms(version: u32, from: Date, tiers: Vec<Tier>) -> ProductTerms {
    ProductTerms {
        product: "sample".to_owned(),
        version,
        from,
        until: None,
        currency: crate::outside::xaf(0).currency(),
        day_count: DayCount::Actual365,
        tiers,
        tax_ppm: 50_000,
        islamic: false,
        minimum: 1,
        maximum: i64::MAX,
        term_days: vec![30],
        early_rate_ppm: 0,
        partial_allowed: false,
        protection: None,
    }
}

fn flat(rate_ppm: i32) -> ProductTerms {
    terms(1, date(2020, 1, 1), vec![tier(0, None, rate_ppm)])
}

// Verifies: SAV-021, SAV-022. Example: SAV-021/a. Example: SAV-022/a.
#[test]
fn thirty_days_accrue_sixty_and_post_once() {
    let day = accrue(1_000_000, 2, &flat(73_000), date(2026, 12, 1)).unwrap();
    assert_eq!(decimal_text(day * 30), "60.000000000000");
    let first = posting(day * 30, 0, 2, 50_000).unwrap();
    let wanted = Posting {
        gross: 6000,
        tax: 300,
        net: 5700,
    };
    assert_eq!(first, Some(wanted));
    assert_eq!(posting(day * 30, 6000, 2, 50_000), Ok(None));
    // A balance corrected downwards posts nothing until the days make it up.
    assert_eq!(posting(day * 29, 6000, 2, 50_000), Ok(None));
    let next = posting(day * 59, 6000, 2, 50_000).unwrap().unwrap();
    assert_eq!(next.gross, 5800);
}

// Verifies: SAV-020, SAV-026.
#[test]
fn gaps_overlaps_negative_rates_and_islamic_products_accrue_nothing() {
    let on = date(2026, 12, 1);
    let at = date(2020, 1, 1);
    for tiers in [
        vec![],
        vec![tier(1, None, 1)],
        vec![tier(0, Some(10), 1), tier(11, None, 1)],
        vec![tier(0, Some(10), 1), tier(9, None, 1)],
        vec![tier(0, None, 1), tier(10, None, 1)],
        vec![tier(0, Some(10), 1)],
        vec![tier(0, Some(0), 1), tier(0, None, 1)],
        vec![tier(0, None, -1)],
        vec![tier(0, None, 1_000_001)],
    ] {
        let refused = terms(1, at, tiers.clone());
        assert!(!refused.is_valid(), "{tiers:?}");
        assert_eq!(accrue(1000, 0, &refused, on), None);
    }
    let mut islamic = flat(50_000);
    islamic.islamic = true;
    assert_eq!(accrue(1000, 0, &islamic, on), None);
}

// Verifies: SAV-021.
#[test]
fn leap_years_small_and_largest_numbers() {
    let mut actual = flat(366_000);
    actual.day_count = DayCount::ActualActual;
    let leap = accrue(1000, 0, &actual, date(2028, 2, 29)).unwrap();
    assert_eq!(decimal_text(leap), "1.000000000000");
    let other = accrue(1000, 0, &actual, date(2027, 2, 28)).unwrap();
    assert_eq!(decimal_text(other), "1.002739726027");
    let one = accrue(1, 3, &flat(1_000_000), date(2027, 1, 1)).unwrap();
    assert_eq!(decimal_text(one), "0.000002739726");
    for decimals in [0, 2, 3] {
        let most = accrue(i64::MAX, decimals, &flat(1_000_000), date(2027, 1, 1));
        assert!(most.unwrap() > 0);
    }
    let too_much = i128::from(i64::MAX) * 2 * 10_i128.pow(12);
    assert_eq!(posting(too_much, 0, 0, 0), Err(savings::Overflow));
}

/// The same day, computed as quotient and rest.
fn simple(balance: i64, decimals: u32, tiers: &[Tier], days: i128) -> i128 {
    let mut yearly = 0;
    for tier in tiers {
        for edge in [(tier.from, 1), (tier.to.unwrap_or(i64::MAX), -1)] {
            let above = i128::from(balance.min(edge.0)) * edge.1;
            yearly -= above * i128::from(tier.rate_ppm);
        }
    }
    let divisor = 1_000_000 * days;
    let scale = 10_i128.pow(12 - decimals);
    yearly / divisor * scale + yearly % divisor * scale / divisor
}

fn random(state: &mut u64, below: u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1);
    (*state >> 16) % below
}

// Verifies: SAV-021, SAV-022, SAV-025.
#[test]
fn random_days_postings_and_corrections_add_up_exactly() {
    let mut seed = 7;
    for _ in 0..300 {
        let edge = 1 + i64::try_from(random(&mut seed, 1_000_000)).unwrap();
        let low = i32::try_from(random(&mut seed, 200_000)).unwrap();
        let high = i32::try_from(random(&mut seed, 200_000)).unwrap();
        let tiers = vec![tier(0, Some(edge), low), tier(edge, None, high)];
        let product = terms(1, date(2020, 1, 1), tiers.clone());
        let decimals = [0_u8, 2, 3][usize::try_from(random(&mut seed, 3)).unwrap()];
        let mut days: Vec<i128> = Vec::new();
        let mut booked = 0_i64;
        for number in 0..90 {
            let balance = i64::try_from(random(&mut seed, 3_000_000_000)).unwrap();
            let day = accrue(balance, decimals, &product, date(2027, 1, 1)).unwrap();
            let wanted = simple(balance, u32::from(decimals), &tiers, 365);
            assert_eq!(day, wanted, "{balance} {edge} {low} {high}");
            days.push(day);
            if number > 10 && random(&mut seed, 9) == 0 {
                days[3] = day / 2;
            }
            if number % 30 == 29 {
                let total: i128 = days.iter().sum();
                if let Some(next) = posting(total, booked, decimals, 150_000).unwrap() {
                    assert_eq!(next.gross, next.tax + next.net);
                    booked += next.gross;
                }
                let one = 10_i128.pow(12 - u32::from(decimals));
                let apart = i128::from(booked) * one - total;
                assert!(apart.abs() * 2 <= one || apart > 0, "{apart}");
            }
        }
    }
}

// Verifies: SAV-024.
#[test]
fn a_lower_rate_waits_for_the_notice_and_a_higher_one_does_not() {
    let all = vec![
        flat(50_000),
        terms(2, date(2027, 3, 15), vec![tier(0, None, 40_000)]),
        terms(3, date(2027, 6, 1), vec![tier(0, None, 60_000)]),
    ];
    let version = |on: Date, informed: &[(u32, Date)]| {
        terms_on(&all, "sample", on, informed, 30).unwrap().version
    };
    assert_eq!(version(date(2027, 4, 1), &[]), 1);
    let late = [(2, date(2027, 3, 10))];
    assert_eq!(version(date(2027, 4, 8), &late), 1);
    assert_eq!(version(date(2027, 4, 9), &late), 2);
    let early = [(2, date(2027, 2, 1))];
    assert_eq!(version(date(2027, 3, 14), &early), 1);
    assert_eq!(version(date(2027, 3, 15), &early), 2);
    assert_eq!(version(date(2027, 6, 1), &[]), 3);
}
