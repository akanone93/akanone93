// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of currencies with the size of their smallest unit.

use crate::MoneyError;
use crate::iso4217::CURRENCIES;

// Private codes for loyalty points. ISO 4217 gives `XPD`, `XPF` and `XPT` another meaning.
const POINTS: &[&str] = &[
    "XPA", "XPB", "XPC", "XPE", "XPG", "XPH", "XPI", "XPJ", "XPK", "XPL", "XPM", "XPN", "XPO",
    "XPP", "XPQ", "XPR", "XPS", "XPU", "XPV", "XPW", "XPX", "XPY", "XPZ",
];

/// A registered currency, or a kind of loyalty points. Its number of decimals comes from the
/// register and never from a caller; a code that is not registered is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Currency {
    code: &'static str,
    decimals: u8,
    // Loyalty points have no number.
    number: Option<u16>,
}

impl Currency {
    /// Reads the three capital letters of a currency of ISO 4217. Refuses everything else, also
    /// the codes of points.
    ///
    /// # Errors
    ///
    /// [`MoneyError::UnknownCurrency`] if the code is not in the table of this release.
    pub fn parse(code: &str) -> Result<Self, MoneyError> {
        CURRENCIES
            .binary_search_by_key(&code, |(letters, _, _)| *letters)
            .ok()
            .and_then(|place| CURRENCIES.get(place))
            .map(|(code, number, decimals)| Self {
                code,
                decimals: *decimals,
                number: Some(*number),
            })
            .ok_or(MoneyError::UnknownCurrency)
    }

    /// Reads the private code of a kind of points, `XP` and one letter. Points have no decimals.
    /// Refuses the code of any money.
    ///
    /// # Errors
    ///
    /// [`MoneyError::UnknownCurrency`] if the code does not name points.
    pub fn parse_points(code: &str) -> Result<Self, MoneyError> {
        POINTS
            .binary_search(&code)
            .ok()
            .and_then(|place| POINTS.get(place))
            .map(|code| Self {
                code,
                decimals: 0,
                number: None,
            })
            .ok_or(MoneyError::UnknownCurrency)
    }

    /// The three letters of the code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.code
    }

    /// How many decimals the smallest unit has.
    #[must_use]
    pub const fn decimals(self) -> u8 {
        self.decimals
    }

    /// Whether this is a kind of loyalty points and not money.
    #[must_use]
    pub const fn is_points(self) -> bool {
        self.number.is_none()
    }

    /// The number of the currency in ISO 4217, as codes for a camera carry it. Points have none.
    #[must_use]
    pub const fn number(self) -> Option<u16> {
        self.number
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-050.
    #[test]
    fn decimals_come_from_the_table() {
        for (code, decimals) in [("ETB", 2), ("NGN", 2), ("RWF", 0), ("KWD", 3), ("CLF", 4)] {
            let currency = Currency::parse(code).unwrap();
            assert_eq!((currency.code(), currency.decimals()), (code, decimals));
            assert!(!currency.is_points());
        }
    }

    // Verifies: ARC-050.
    #[test]
    fn unknown_codes_are_refused() {
        for code in [
            "", "ET", "ETBB", "etb", "Etb", " ETB", "ÉTB", "XXX", "XTS", "XAU", "ZZZ",
        ] {
            assert_eq!(Currency::parse(code), Err(MoneyError::UnknownCurrency));
            assert_eq!(
                Currency::parse_points(code),
                Err(MoneyError::UnknownCurrency)
            );
        }
    }

    // Verifies: ARC-050.
    #[test]
    fn points_are_never_read_as_money() {
        let points = Currency::parse_points("XPA").unwrap();
        assert!(points.is_points());
        assert_eq!(points.decimals(), 0);
        for code in POINTS {
            assert_eq!(Currency::parse(code), Err(MoneyError::UnknownCurrency));
        }
        for code in ["XPD", "XPF", "XPT", "ETB"] {
            assert_eq!(
                Currency::parse_points(code),
                Err(MoneyError::UnknownCurrency)
            );
        }
        assert!(Currency::parse("XPF").is_ok());
    }

    // Verifies: ARC-050.
    #[test]
    fn every_code_of_the_lists_is_found_once() {
        let letters = CURRENCIES.iter().map(|(code, _, _)| *code);
        assert!(letters.clone().is_sorted_by(|left, right| left < right));
        assert!(POINTS.is_sorted_by(|left, right| left < right));
        for code in letters.chain(POINTS.iter().copied()) {
            let (money, points) = (Currency::parse(code), Currency::parse_points(code));
            assert_eq!(money.is_ok(), points.is_err(), "{code}");
        }
        let mut numbers: Vec<u16> = CURRENCIES.iter().map(|(_, number, _)| *number).collect();
        numbers.sort_unstable();
        assert!(numbers.is_sorted_by(|left, right| left < right));
    }
}
