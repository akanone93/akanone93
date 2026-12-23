// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of currencies with the size of their smallest unit.

use crate::MoneyError;

// The lists hold every code of the ISO 4217 table of 2026-01-01 that has a smallest unit. Codes
// without one (precious metals, units of account, test codes) are not money here. Each list is
// sorted, because it is searched by halves.

const NO_DECIMALS: &[&str] = &[
    "BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "UYI", "VND",
    "VUV", "XAF", "XOF", "XPF",
];

const TWO_DECIMALS: &[&str] = &[
    "AED", "AFN", "ALL", "AMD", "AOA", "ARS", "AUD", "AWG", "AZN", "BAM", "BBD", "BDT", "BMD",
    "BND", "BOB", "BOV", "BRL", "BSD", "BTN", "BWP", "BYN", "BZD", "CAD", "CDF", "CHE", "CHF",
    "CHW", "CNY", "COP", "COU", "CRC", "CUP", "CVE", "CZK", "DKK", "DOP", "DZD", "EGP", "ERN",
    "ETB", "EUR", "FJD", "FKP", "GBP", "GEL", "GHS", "GIP", "GMD", "GTQ", "GYD", "HKD", "HNL",
    "HTG", "HUF", "IDR", "ILS", "INR", "IRR", "JMD", "KES", "KGS", "KHR", "KPW", "KYD", "KZT",
    "LAK", "LBP", "LKR", "LRD", "LSL", "MAD", "MDL", "MGA", "MKD", "MMK", "MNT", "MOP", "MRU",
    "MUR", "MVR", "MWK", "MXN", "MXV", "MYR", "MZN", "NAD", "NGN", "NIO", "NOK", "NPR", "NZD",
    "PAB", "PEN", "PGK", "PHP", "PKR", "PLN", "QAR", "RON", "RSD", "RUB", "SAR", "SBD", "SCR",
    "SDG", "SEK", "SGD", "SHP", "SLE", "SOS", "SRD", "SSP", "STN", "SVC", "SYP", "SZL", "THB",
    "TJS", "TMT", "TOP", "TRY", "TTD", "TWD", "TZS", "UAH", "USD", "USN", "UYU", "UZS", "VED",
    "VES", "WST", "XAD", "XCD", "XCG", "YER", "ZAR", "ZMW", "ZWG",
];

const THREE_DECIMALS: &[&str] = &["BHD", "IQD", "JOD", "KWD", "LYD", "OMR", "TND"];

const FOUR_DECIMALS: &[&str] = &["CLF", "UYW"];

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
    points: bool,
}

impl Currency {
    /// Reads the three capital letters of a currency of ISO 4217. Refuses everything else, also
    /// the codes of points.
    ///
    /// # Errors
    ///
    /// [`MoneyError::UnknownCurrency`] if the code is not in the table of this release.
    pub fn parse(code: &str) -> Result<Self, MoneyError> {
        [
            (0, NO_DECIMALS),
            (2, TWO_DECIMALS),
            (3, THREE_DECIMALS),
            (4, FOUR_DECIMALS),
        ]
        .into_iter()
        .find_map(|(decimals, codes)| {
            find(codes, code).map(|code| Self {
                code,
                decimals,
                points: false,
            })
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
        find(POINTS, code)
            .map(|code| Self {
                code,
                decimals: 0,
                points: true,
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
        self.points
    }
}

fn find(codes: &'static [&'static str], code: &str) -> Option<&'static str> {
    let place = codes.binary_search(&code).ok()?;
    codes.get(place).copied()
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
        let lists = [
            NO_DECIMALS,
            TWO_DECIMALS,
            THREE_DECIMALS,
            FOUR_DECIMALS,
            POINTS,
        ];
        for list in lists {
            assert!(list.is_sorted_by(|left, right| left < right));
        }
        for code in lists.concat() {
            assert_eq!(lists.iter().filter(|list| list.contains(&code)).count(), 1);
            assert!(
                Currency::parse(code)
                    .or_else(|_| Currency::parse_points(code))
                    .is_ok()
            );
        }
    }
}
