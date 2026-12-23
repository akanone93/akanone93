// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Percentages.

use crate::MoneyError;

/// A percentage in parts per million: 1.5% is `15000`. It is never below zero and can be above
/// 100%.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ppm(i32);

impl Ppm {
    /// 0%.
    pub const ZERO: Self = Self(0);
    /// 100%.
    pub const WHOLE: Self = Self(1_000_000);

    /// A percentage of `parts` parts per million.
    ///
    /// # Errors
    ///
    /// [`MoneyError::NegativePercentage`] below zero.
    pub const fn new(parts: i32) -> Result<Self, MoneyError> {
        if parts < 0 {
            Err(MoneyError::NegativePercentage)
        } else {
            Ok(Self(parts))
        }
    }

    /// The parts per million.
    #[must_use]
    pub const fn parts(self) -> i32 {
        self.0
    }

    /// Adds two percentages.
    ///
    /// # Errors
    ///
    /// [`MoneyError::Overflow`] if the sum is too large.
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyError> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or(MoneyError::Overflow)
    }

    /// Takes `other` away from this percentage.
    ///
    /// # Errors
    ///
    /// [`MoneyError::NegativePercentage`] if `other` is larger.
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyError> {
        // Both numbers are at least zero, so the difference always fits.
        self.0
            .checked_sub(other.0)
            .ok_or(MoneyError::Overflow)
            .and_then(Self::new)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-050.
    #[test]
    fn a_percentage_is_never_below_zero() {
        assert_eq!(Ppm::new(0), Ok(Ppm::ZERO));
        assert_eq!(Ppm::new(i32::MAX).map(Ppm::parts), Ok(i32::MAX));
        for parts in [-1, i32::MIN] {
            assert_eq!(Ppm::new(parts), Err(MoneyError::NegativePercentage));
        }
        assert_eq!(
            Ppm::ZERO.checked_sub(Ppm::WHOLE),
            Err(MoneyError::NegativePercentage)
        );
    }

    // Verifies: ARC-050.
    #[test]
    fn a_sum_that_does_not_fit_is_refused() {
        let most = Ppm::new(i32::MAX).unwrap();
        assert_eq!(most.checked_add(Ppm::ZERO), Ok(most));
        assert_eq!(most.checked_add(most), Err(MoneyError::Overflow));
        assert_eq!(most.checked_sub(most), Ok(Ppm::ZERO));
    }
}
