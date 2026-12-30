// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fees as functions of the amount, compared for every single amount.

use kit_money::{Currency, Money, MoneyError, Ppm};

use crate::tariff::{BandValue, NoPieces, Tariff};

/// A range of amounts in which a fee is a fixed part and a sum of shares.
#[derive(Debug, Clone)]
struct Stretch {
    from: i64,
    to: i64,
    fixed: i128,
    shares: Vec<Ppm>,
}

/// The sum of several tariffs over a range of amounts.
#[derive(Debug, Clone)]
pub(crate) struct Curve {
    currency: Currency,
    stretches: Vec<Stretch>,
}

/// An amount and what it costs on both sides of a comparison.
pub(crate) struct Difference {
    pub(crate) amount: i64,
    pub(crate) left: Money,
    pub(crate) right: Money,
}

fn share_of(currency: Currency, units: i64, share: Ppm) -> Result<i128, MoneyError> {
    Ok(i128::from(
        Money::new(currency, units).percentage(share)?.minor_units(),
    ))
}

fn money(currency: Currency, units: i128) -> Result<Money, MoneyError> {
    let units = i64::try_from(units).map_err(|_| MoneyError::Overflow)?;
    Ok(Money::new(currency, units))
}

impl Stretch {
    fn value(&self, currency: Currency, units: i64) -> Result<i128, MoneyError> {
        self.shares.iter().try_fold(self.fixed, |sum, share| {
            sum.checked_add(share_of(currency, units, *share)?)
                .ok_or(MoneyError::Overflow)
        })
    }

    fn slope(&self) -> i64 {
        self.shares.iter().fold(0_i64, |sum, share| {
            sum.saturating_add(i64::from(share.parts()))
        })
    }
}

impl Curve {
    /// The sum of the tariffs over the range.
    pub(crate) fn of<'t>(
        currency: Currency,
        range: (i64, i64),
        tariffs: impl IntoIterator<Item = &'t Tariff>,
    ) -> Result<Self, NoPieces> {
        let (from, to) = range;
        let mut stretches = vec![Stretch {
            from,
            to,
            fixed: 0,
            shares: Vec::new(),
        }];
        for tariff in tariffs {
            let pieces = tariff.pieces(currency, range)?;
            let mut joined = Vec::new();
            for stretch in &stretches {
                for piece in &pieces {
                    let (from, to) = (stretch.from.max(piece.from), stretch.to.min(piece.to));
                    if from > to {
                        continue;
                    }
                    let mut next = Stretch {
                        from,
                        to,
                        ..stretch.clone()
                    };
                    match piece.value {
                        BandValue::Fixed(units) => {
                            next.fixed = next
                                .fixed
                                .checked_add(i128::from(units))
                                .ok_or(MoneyError::Overflow)?;
                        }
                        BandValue::Share(share) => next.shares.push(share),
                    }
                    joined.push(next);
                }
            }
            stretches = joined;
        }
        Ok(Self {
            currency,
            stretches,
        })
    }

    /// The first amount at which the fee is above `largest`, with the fee. A fee never falls
    /// within a stretch, so the end of each stretch decides.
    pub(crate) fn above(&self, largest: i64) -> Result<Option<(i64, Money)>, MoneyError> {
        for stretch in &self.stretches {
            let fee = stretch.value(self.currency, stretch.to)?;
            if fee > i128::from(largest) {
                return Ok(Some((stretch.to, money(self.currency, fee)?)));
            }
        }
        Ok(None)
    }

    /// An amount for which this curve is above the other one, if there is any. The answer is
    /// exact, also where only the rounding makes the difference.
    pub(crate) fn exceeds(&self, other: &Self) -> Result<Option<Difference>, MoneyError> {
        for left in &self.stretches {
            for right in &other.stretches {
                let range = (left.from.max(right.from), left.to.min(right.to));
                if range.0 > range.1 {
                    continue;
                }
                if let Some(amount) = exceeds_within(self.currency, left, right, range)? {
                    return Ok(Some(Difference {
                        amount,
                        left: money(self.currency, left.value(self.currency, amount)?)?,
                        right: money(self.currency, right.value(self.currency, amount)?)?,
                    }));
                }
            }
        }
        Ok(None)
    }
}

/// Shares that stand on both sides cancel each other for every amount.
fn without_common(left: &[Ppm], right: &[Ppm]) -> (Vec<Ppm>, Vec<Ppm>) {
    let mut right = right.to_vec();
    let mut rest = Vec::new();
    for share in left {
        match right.iter().position(|other| other == share) {
            Some(place) => {
                right.swap_remove(place);
            }
            None => rest.push(*share),
        }
    }
    (rest, right)
}

fn greatest_common_divisor(mut one: i64, mut other: i64) -> i64 {
    while other != 0 {
        let rest = one.checked_rem(other).unwrap_or(0);
        one = other;
        other = rest;
    }
    one
}

/// Rounding repeats itself: after `period` more units every share has grown by an even number,
/// so the difference has changed by a fixed step. The largest difference therefore lies in the
/// last period of the range if the step is above zero, and in the first one otherwise.
fn exceeds_within(
    currency: Currency,
    left: &Stretch,
    right: &Stretch,
    (from, to): (i64, i64),
) -> Result<Option<i64>, MoneyError> {
    let (mine, theirs) = without_common(&left.shares, &right.shares);
    let short = |fixed, shares| Stretch {
        from,
        to,
        fixed,
        shares,
    };
    let (left, right) = (short(left.fixed, mine), short(right.fixed, theirs));
    let whole = i64::from(Ppm::WHOLE.parts());
    let divisor = left
        .shares
        .iter()
        .chain(&right.shares)
        .fold(whole, |sum, share| {
            greatest_common_divisor(sum, i64::from(share.parts()))
        });
    let is_flat = left.shares.is_empty() && right.shares.is_empty();
    let period = if is_flat {
        1
    } else {
        whole
            .checked_div(divisor)
            .unwrap_or(whole)
            .saturating_mul(2)
    };
    let (first, last) = if left.slope() > right.slope() {
        (to.saturating_sub(period.saturating_sub(1)).max(from), to)
    } else {
        (from, from.saturating_add(period.saturating_sub(1)).min(to))
    };
    for amount in first..=last {
        if left.value(currency, amount)? > right.value(currency, amount)? {
            return Ok(Some(amount));
        }
    }
    Ok(None)
}
