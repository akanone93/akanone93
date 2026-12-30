// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the types say, and texts of the right signs with the wrong length.

use kit_money::{Instant, MoneyError};

#[test]
fn every_refusal_says_what_was_wrong() {
    let all = [
        MoneyError::UnknownCurrency,
        MoneyError::MalformedText,
        MoneyError::OutOfRange,
        MoneyError::Overflow,
    ];
    let said: std::collections::BTreeSet<String> = all.iter().map(ToString::to_string).collect();
    assert_eq!(said.len(), all.len());
    assert!(said.iter().all(|text| text.len() > 10), "{said:?}");
}

#[test]
fn a_moment_has_exactly_one_form() {
    let whole = "2026-03-10T09:00:00.000Z";
    assert!(Instant::parse(whole).is_ok());
    for text in [
        "2026-03-10T09:00:00.000",
        "2026-03-10T09:00:00.000Z ",
        "2026-03-10T09:00:00.000ZZ",
        "2026-03-10",
        "",
    ] {
        let refused = Instant::parse(text).map_err(|refused| refused.to_string());
        assert!(refused.is_err_and(|said| said.len() > 10), "{text}");
    }
}
