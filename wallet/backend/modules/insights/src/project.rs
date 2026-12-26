// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The forecast of §4 in integer minor units. The balance of day `t` is the balance of today,
//! plus what is known to come, less what is known to go, less `t` mean days of spending; the
//! band is 1.28 standard deviations times the root of `t`. Each figure is rounded to the
//! nearest minor unit, half up, and every step is checked.

use crate::Fault;

/// The days that are forecast.
pub(crate) const AHEAD: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Day {
    pub(crate) expected: i64,
    pub(crate) low: i64,
    pub(crate) high: i64,
}

/// What the spending of the past days says.
#[derive(Clone, Copy, Debug)]
struct Spread {
    days: i128,
    sum: i128,
    /// `n·Σx² − (Σx)²`, the variance times `n²`.
    scatter: u128,
}

fn spread(daily: &[i64], days: u32) -> Option<Spread> {
    let n = i128::from(days);
    let mut sum = 0_i128;
    let mut squares = 0_i128;
    for &spent in daily {
        let spent = i128::from(spent);
        sum = sum.checked_add(spent)?;
        squares = squares.checked_add(spent.checked_mul(spent)?)?;
    }
    let scatter = n.checked_mul(squares)?.checked_sub(sum.checked_mul(sum)?)?;
    Some(Spread {
        days: n,
        sum,
        scatter: u128::try_from(scatter).ok()?,
    })
}

/// `a / b` to the nearest whole number, half up; `b` is positive.
fn rounded(a: i128, b: i128) -> Option<i128> {
    let twice = a.checked_mul(2)?.checked_add(b)?;
    twice.checked_div_euclid(b.checked_mul(2)?)
}

impl Spread {
    /// `t` mean days of spending.
    fn spent(self, t: i128) -> Option<i64> {
        i64::try_from(rounded(t.checked_mul(self.sum)?, self.days)?).ok()
    }

    /// `1.28 · s · √t`: the root of `16384 · t · scatter / (10000 · n²)`.
    fn band(self, t: i128) -> Option<i64> {
        let t = u128::try_from(t).ok()?;
        let n = u128::try_from(self.days).ok()?;
        let above = self.scatter.checked_mul(t)?.checked_mul(16_384)?;
        let below = n.checked_mul(n)?.checked_mul(10_000)?;
        // round(√x) = ⌊(⌊√(4x)⌋ + 1) / 2⌋
        let root = above.checked_mul(4)?.checked_div(below)?.isqrt();
        i64::try_from(root.checked_add(1)?.checked_div(2)?).ok()
    }
}

/// The thirty days after today. `daily` holds the sums of the days on which something was
/// spent, out of `days` days; `known` holds a day from 1 and a signed amount.
///
/// # Errors
/// A figure does not fit: nothing is forecast then.
pub(crate) fn project(
    balance: i64,
    daily: &[i64],
    days: u32,
    known: &[(u32, i64)],
) -> Result<Vec<Day>, Fault> {
    let over = || Fault::Damaged("forecast");
    if days == 0 || u32::try_from(daily.len()).map_or(true, |n| n > days) {
        return Err(over());
    }
    let spread = spread(daily, days).ok_or_else(over)?;
    let mut flow = balance;
    let mut found = Vec::new();
    for t in 1..=AHEAD {
        for (_, amount) in known.iter().filter(|(day, _)| *day == t) {
            flow = flow.checked_add(*amount).ok_or_else(over)?;
        }
        let spent = spread.spent(i128::from(t)).ok_or_else(over)?;
        let expected = flow.checked_sub(spent).ok_or_else(over)?;
        let band = spread.band(i128::from(t)).ok_or_else(over)?;
        found.push(Day {
            expected,
            low: expected.checked_sub(band).ok_or_else(over)?,
            high: expected.checked_add(band).ok_or_else(over)?,
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::{Day, project};

    /// 90 days of mean 100.00 and standard deviation 40.00, rent of 2,500.00 in five days.
    // Verifies: INS-042.
    #[test]
    fn the_example_of_the_document_comes_out_to_the_cent() {
        let daily: Vec<i64> = (0..90).map(|n| [6_000, 14_000][n % 2]).collect();
        let days = project(300_000, &daily, 90, &[(5, -250_000)]).unwrap();
        assert_eq!(days.len(), 30);
        assert_eq!(days[3].expected, 260_000);
        let fifth = Day {
            expected: 0,
            low: -11_449,
            high: 11_449,
        };
        assert_eq!(days[4], fifth);
    }

    // Verifies: INS-042.
    #[test]
    fn a_figure_that_does_not_fit_forecasts_nothing() {
        assert!(project(i64::MIN, &[1], 30, &[]).is_err());
        assert!(project(0, &[i64::MAX, i64::MAX], 30, &[]).is_err());
        assert!(project(i64::MAX, &[], 30, &[(1, 1)]).is_err());
        assert!(project(0, &[1, 1], 1, &[]).is_err());
        assert!(project(0, &[], 0, &[]).is_err());
    }

    /// The formulas of §4 once more, day by day over every day, with no shortcut.
    #[test]
    fn a_plain_second_calculation_gives_the_same_days() {
        for seed in 1..40_i64 {
            let days = 30 + u32::try_from(seed * 7 % 61).unwrap();
            let daily: Vec<i64> = (0..i64::from(days) / 2)
                .map(|n| (n * seed * 7_919) % 50_000)
                .collect();
            let known = [(1, -seed * 1_000), (7, 250_000), (7, -13), (30, -1)];
            let found = project(1_000_000, &daily, days, &known).unwrap();
            let n = i128::from(days);
            let mut every = vec![0_i128; usize::try_from(days).unwrap()];
            for (to, spent) in every.iter_mut().zip(&daily) {
                *to = i128::from(*spent);
            }
            let sum: i128 = every.iter().sum();
            // The variance is `apart / n³`.
            let apart: i128 = every.iter().map(|d| (n * d - sum).pow(2)).sum();
            for (t, day) in (1..).zip(&found) {
                let flow: i64 = known.iter().filter(|k| k.0 <= t).map(|k| k.1).sum();
                let t = i128::from(t);
                let spent = i128::from(1_000_000 + flow - day.expected);
                assert!((spent * n - t * sum).abs() * 2 <= n, "{seed} {t}");
                // (1.28 s √t)² lies between (band ∓ 1)².
                let band = i128::from(day.high - day.expected);
                let squared = 16_384 * apart * t;
                let unit = 10_000 * n.pow(3);
                assert!((band - 1).max(0).pow(2) * unit <= squared, "{seed} {t}");
                assert!(squared <= (band + 1).pow(2) * unit, "{seed} {t}");
                assert_eq!(day.high - day.expected, day.expected - day.low);
            }
        }
    }
}
