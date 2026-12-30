// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a product of the window may be (`RCH-070`–`RCH-072`): one contract type, the words of
//! that type, a price that is fixed, no interest and no mixing with money that earns it.

use std::collections::BTreeSet;

use kit_contract::Code;
use kit_errors::GeneralError;
use kit_ids::CalendarDate;

use super::books::approved;
use crate::ReachError;
use crate::names::fold;
use crate::settings::WindowProduct;
use crate::texts::TextPack;

/// The ledger account of late amounts, which are given to charity (`ledger.md` §15).
pub const LATE_ACCOUNT: &str = "2510";

/// Every product has a code of its own, so that it has one contract type, and a window.
///
/// # Errors
/// `StoppedForSafety`: settings that say two things sell nothing.
pub fn check_products(products: &[WindowProduct]) -> Result<(), GeneralError> {
    let sound = |code: &str| {
        Code::parse(code).is_ok()
            && code.starts_with(|c: char| c.is_ascii_lowercase())
            && code.len() <= 40
            && code
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    let mut seen = BTreeSet::new();
    let good = products
        .iter()
        .all(|p| sound(&p.code) && sound(&p.window) && seen.insert(p.code.as_str()));
    good.then_some(()).ok_or(GeneralError::StoppedForSafety)
}

/// Every product of a release has an approval of the board that holds today.
///
/// # Errors
/// `ContractApprovalMissing`: `config.Validate` refuses the release (`RCH-074`).
pub fn check_approvals(products: &[WindowProduct], today: CalendarDate) -> Result<(), ReachError> {
    let all = products.iter().all(|p| approved(p, today));
    all.then_some(()).ok_or(ReachError::ContractApprovalMissing)
}

/// What the terms and fees of a release of a window product do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terms {
    /// Interest is charged or paid.
    pub interest: bool,
    /// A term or a fee can raise the price after signing.
    pub price_can_rise: bool,
    /// A late amount is booked to income.
    pub late_amount_is_income: bool,
}

/// Why the terms of a release are refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermsFault {
    /// Interest.
    Interest,
    /// The price is not fixed at signing.
    PriceCanRise,
    /// A late amount as income.
    LateAmountIsIncome,
}

/// Every fault of the terms; a release passes only with none.
#[must_use]
pub fn check_terms(terms: Terms) -> Vec<TermsFault> {
    let faults = [
        (terms.interest, TermsFault::Interest),
        (terms.price_can_rise, TermsFault::PriceCanRise),
        (terms.late_amount_is_income, TermsFault::LateAmountIsIncome),
    ];
    faults.into_iter().filter(|f| f.0).map(|f| f.1).collect()
}

/// What an account holds, as far as mixing goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holding {
    /// Money of a window product.
    Window,
    /// Money that earns or costs interest.
    InterestBearing,
    /// Money that does neither, such as the own wallet.
    Ordinary,
}

/// Whether money may move so: never between a window product and an interest-bearing one, and
/// never as interest into or out of the window (`RCH-071`).
#[must_use]
pub fn may_move(from: Holding, to: Holding, is_interest: bool) -> bool {
    let window = from == Holding::Window || to == Holding::Window;
    let bearing = from == Holding::InterestBearing || to == Holding::InterestBearing;
    !(window && (bearing || is_interest))
}

/// The words that a text of a window product must not hold, folded; nothing for a language
/// without a list, which is then refused.
fn forbidden(language: &str) -> Option<&'static [&'static str]> {
    Some(match language.split('-').next()? {
        "en" => &["interest", "usur", "riba"],
        "fr" => &["interet", "usur", "riba"],
        "es" => &["interes", "usur"],
        "pt" => &["juro", "usur"],
        "ar" => &["فائده", "فوائد", "ربا"],
        "am" => &["ወለድ"],
        "sw" => &["riba"],
        "hi" => &["ब्याज", "सूद"],
        "zh" => &["利息", "利率", "利钱", "高利"],
        "id" => &["bunga", "riba"],
        _ => return None,
    })
}

/// Whether a text holds a word. Latin words count where one begins so; the other scripts join
/// words to their endings and articles, so there any place counts.
fn holds(text: &str, word: &str) -> bool {
    if word.is_ascii() {
        let mut words = text.split(|c: char| !c.is_alphanumeric());
        words.any(|one| one.starts_with(word))
    } else {
        text.contains(word)
    }
}

/// Every text of the window that holds a word for interest, as key and language. The texts are
/// those whose key begins with `window.` or `product.<code>.` of a window product.
#[must_use]
pub fn forbidden_in_texts(pack: &TextPack, products: &[WindowProduct]) -> Vec<(String, String)> {
    let mut prefixes: Vec<_> = products
        .iter()
        .map(|p| format!("product.{}.", p.code))
        .collect();
    prefixes.push("window.".to_owned());
    let of_window = |key: &str| prefixes.iter().any(|p| key.starts_with(p.as_str()));
    let mut found = Vec::new();
    for (key, translations) in pack.texts.iter().filter(|(key, _)| of_window(key)) {
        for (language, text) in translations {
            let folded = fold(&text.text.replace('\u{ad}', ""));
            let wrong = forbidden(language)
                .is_none_or(|words| words.iter().any(|word| holds(&folded, &fold(word))));
            if wrong {
                found.push((key.clone(), language.clone()));
            }
        }
    }
    found
}
