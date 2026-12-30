// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts, dates, times and phone numbers as a language and region write them (`RCH-004`).
//! Amounts stay whole minor units: only their text is changed. Names are never touched.

use kit_money::Money;

/// The order of the parts of a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateOrder {
    /// Day, month, year.
    Dmy,
    /// Month, day, year.
    Mdy,
    /// Year, month, day.
    Ymd,
}

/// How a language of the institution writes numbers, dates and hours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formats {
    /// Between whole and part.
    pub decimal: char,
    /// Between groups of digits.
    pub group: Option<char>,
    /// Digits of the groups after the first one of three: 3, or 2 where groups are of two.
    pub later_group: u8,
    /// The order of a date.
    pub date_order: DateOrder,
    /// Between the parts of a date.
    pub date_separator: char,
    /// Hours to 24, else to 12 with the words for before and after noon.
    pub hours_24: bool,
    /// Sizes of the groups of a phone number after its country code, from the left.
    pub phone_groups: Vec<u8>,
}

impl Default for Formats {
    fn default() -> Self {
        Self {
            decimal: '.',
            group: Some(','),
            later_group: 3,
            date_order: DateOrder::Dmy,
            date_separator: '/',
            hours_24: true,
            phone_groups: Vec::new(),
        }
    }
}

/// The digits of a whole number with its groups.
fn grouped(digits: &str, formats: &Formats) -> String {
    let Some(separator) = formats.group else {
        return digits.to_owned();
    };
    let later = usize::from(formats.later_group.max(2));
    let mut out = Vec::new();
    let (mut size, mut run) = (3_usize, 0_usize);
    for digit in digits.chars().rev() {
        if run == size {
            out.push(separator);
            (size, run) = (later, 0);
        }
        out.push(digit);
        run = run.saturating_add(1);
    }
    out.into_iter().rev().collect()
}

/// An amount with the code of its currency before it, joined by a space that does not break.
#[must_use]
pub fn amount(money: Money, formats: &Formats) -> String {
    let plain = money.to_decimal_text();
    let (sign, plain) = plain
        .strip_prefix('-')
        .map_or(("", &*plain), |rest| ("-", rest));
    let (whole, part) = plain
        .split_once('.')
        .map_or((plain, None), |(w, p)| (w, Some(p)));
    let mut number = format!("{sign}{}", grouped(whole, formats));
    if let Some(part) = part {
        number.push(formats.decimal);
        number.push_str(part);
    }
    format!("{}\u{a0}{number}", money.currency().code())
}

/// A date from its year, month and day in the calendar that is shown.
#[must_use]
pub fn date(year: i32, month: u8, day: u8, formats: &Formats) -> String {
    let (y, m, d) = (
        format!("{year:04}"),
        format!("{month:02}"),
        format!("{day:02}"),
    );
    let parts = match formats.date_order {
        DateOrder::Dmy => [d, m, y],
        DateOrder::Mdy => [m, d, y],
        DateOrder::Ymd => [y, m, d],
    };
    parts.join(&formats.date_separator.to_string())
}

/// A phone number: the country code and the rest in its groups; digits that are left over stay
/// together. Anything but `+` and digits is given back as it is.
#[must_use]
pub fn phone(number: &str, country_code_digits: u8, formats: &Formats) -> String {
    let Some(digits) = number.strip_prefix('+') else {
        return number.to_owned();
    };
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return number.to_owned();
    }
    let split = digits.split_at_checked(usize::from(country_code_digits));
    let Some((code, mut rest)) = split else {
        return number.to_owned();
    };
    let mut out = format!("+{code}");
    for size in &formats.phone_groups {
        let Some((group, left)) = rest.split_at_checked(usize::from(*size)) else {
            break;
        };
        out.push('\u{a0}');
        out.push_str(group);
        rest = left;
    }
    if !rest.is_empty() {
        out.push('\u{a0}');
        out.push_str(rest);
    }
    out
}
