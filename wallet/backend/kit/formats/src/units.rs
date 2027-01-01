// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts and days as the formats write them.

use kit_money::{Currency, Money};

/// The minor units of `12.50` or `12,50` with exactly one mark at most, without sign, exponent
/// or grouping. More decimals than the currency has are allowed only if they are zero.
pub(crate) fn units(text: &str, mark: char, decimals: u8) -> Option<i64> {
    let (whole, part) = text.split_once(mark).unwrap_or((text, ""));
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || text.len() > 20 || !digits(whole) || !digits(part) {
        return None;
    }
    let decimals = usize::from(decimals);
    let kept: String = part.chars().take(decimals).collect();
    if part.chars().skip(decimals).any(|digit| digit != '0') {
        return None;
    }
    let text = format!("{whole}{kept:0<decimals$}");
    text.parse().ok()
}

/// A positive amount of money with its currency.
pub(crate) fn money(text: &str, mark: char, currency: &str) -> Option<Money> {
    let currency = Currency::parse(currency).ok()?;
    let units = units(text, mark, currency.decimals())?;
    Some(Money::new(currency, units))
}

/// The amount with a point, as ISO 20022 writes it.
pub(crate) fn decimal(amount: Money) -> Option<String> {
    let decimals = usize::from(amount.currency().decimals());
    let units = u64::try_from(amount.minor_units()).ok()?;
    let width = decimals.checked_add(1)?;
    let text = format!("{units:0>width$}");
    let (whole, part) = text.split_at_checked(text.len().checked_sub(decimals)?)?;
    Some(if part.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{part}")
    })
}

/// A day as `YYYY-MM-DD` that the calendar has.
pub(crate) fn day(text: &str) -> Option<String> {
    let text = text.get(..10)?;
    let mut parts = text.split('-');
    let mut next = |length: usize| {
        let part = parts.next().filter(|part| part.len() == length)?;
        part.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        part.parse::<u32>().ok()
    };
    let (year, month, of_month) = (next(4)?, next(2)?, next(2)?);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let longest = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return None,
    };
    (1..=longest).contains(&of_month).then(|| text.to_owned())
}

/// A reference or code: printable ASCII without markup, as long as the format allows.
pub(crate) fn plain(text: &str, longest: usize) -> Option<&str> {
    let fits = |b: u8| (b' '..=b'~').contains(&b) && !matches!(b, b'<' | b'>' | b'&');
    (!text.is_empty() && text.len() <= longest && text.bytes().all(fits)).then_some(text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    // Verifies: CNX-058.
    #[test]
    fn an_amount_is_read_exactly_or_not_at_all() {
        assert_eq!(units("12.5", '.', 2), Some(1_250));
        assert_eq!(units("12.500", '.', 2), Some(1_250));
        assert_eq!(units("7", '.', 0), Some(7));
        assert_eq!(units("12,", ',', 3), Some(12_000));
        for wrong in [
            "",
            ".5",
            "12.505",
            "-1",
            "+1",
            "1e3",
            "1 000",
            "1.2.3",
            "١٢",
            "99999999999999999999",
        ] {
            assert_eq!(units(wrong, '.', 2), None, "{wrong}");
        }
        for (currency, minor, text) in [
            ("KWD", 5, "0.005"),
            ("XAF", 70, "70"),
            ("EUR", 1_234, "12.34"),
        ] {
            let amount = Money::new(Currency::parse(currency).unwrap(), minor);
            assert_eq!(decimal(amount).as_deref(), Some(text));
            assert_eq!(money(text, '.', currency), Some(amount));
        }
    }

    #[test]
    fn a_day_is_one_of_the_calendar() {
        assert_eq!(day("2028-02-29T10:00:00Z").as_deref(), Some("2028-02-29"));
        for wrong in [
            "2027-02-29",
            "2027-13-01",
            "2027-00-10",
            "27-01-01",
            "2027-1-01",
            "2100-02-29",
        ] {
            assert_eq!(day(wrong), None, "{wrong}");
        }
    }
}
