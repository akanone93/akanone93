// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! MT940, the older statement of an account in lines with a tag.

use kit_money::{Currency, Money};

use crate::statement::{Entry, Side, Statement};
use crate::units::{day, money, plain};
use crate::{FILE_BYTES, FormatFault};

const LINES: usize = 5_000_000;
const LONGEST_LINE: usize = 1_024;

/// `270301` as a day of this century.
fn short(text: &str) -> Option<String> {
    let (year, rest) = text.split_at_checked(2)?;
    let (month, of_month) = rest.split_at_checked(2)?;
    day(&format!("20{year}-{month}-{of_month}"))
}

/// `C270301EUR12,50`, a balance.
fn balance(text: &str) -> Option<Money> {
    let (mark, rest) = text.split_at_checked(1)?;
    let (date, rest) = rest.split_at_checked(6)?;
    let (currency, amount) = rest.split_at_checked(3)?;
    short(date)?;
    let amount = money(amount, ',', currency)?;
    match mark {
        "C" => Some(amount),
        "D" => Some(Money::new(
            amount.currency(),
            amount.minor_units().checked_neg()?,
        )),
        _ => None,
    }
}

/// `2703010301C12,50NTRFK1//B1`, an entry. The day of the booking has no year: it is the one of
/// the value date, or the next or last one where the two lie around the turn of a year.
fn entry(text: &str, currency: Currency) -> Option<Entry> {
    let text = text.lines().next()?;
    let (value, mut rest) = text.split_at_checked(6)?;
    let value_date = short(value)?;
    let mut booked_on = value_date.clone();
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        let (booked, after) = rest.split_at_checked(4)?;
        rest = after;
        let year: i32 = value_date.get(..4)?.parse().ok()?;
        let turn = match (value_date.get(5..7)?, booked.get(..2)?) {
            ("12", "01") => 1,
            ("01", "12") => -1,
            _ => 0,
        };
        let (month, of_month) = booked.split_at_checked(2)?;
        let year = year.checked_add(turn)?;
        booked_on = day(&format!("{year}-{month}-{of_month}"))?;
    }
    let reversed = rest.strip_prefix('R');
    let (mark, after) = reversed.unwrap_or(rest).split_at_checked(1)?;
    let side = match (mark, reversed.is_some()) {
        ("C", false) | ("D", true) => Side::Credit,
        ("D", false) | ("C", true) => Side::Debit,
        _ => return None,
    };
    // The third letter of the currency may stand before the amount.
    let digits = after
        .find(|c: char| c.is_ascii_digit())
        .filter(|at| *at <= 1)?;
    let after = after.get(digits..)?;
    let end = after.find(|c: char| !c.is_ascii_digit() && c != ',')?;
    let (amount, after) = after.split_at_checked(end)?;
    let (code, references) = after.split_at_checked(4)?;
    let (own, bank) = references
        .split_once("//")
        .map_or((references, None), |(own, bank)| (own, Some(bank)));
    let own = plain(own.trim(), 35).filter(|own| *own != "NONREF");
    Some(Entry {
        side,
        amount: money(amount, ',', currency.code()).filter(|_| amount.contains(','))?,
        reversal: reversed.is_some(),
        booked_on,
        value_date,
        references: own.map(str::to_owned).into_iter().collect(),
        external: bank.and_then(|b| plain(b.trim(), 35)).map(str::to_owned),
        code: Some(plain(code, 4)?.to_owned()),
    })
}

/// The fields of a message: a tag between colons and its lines.
fn fields(text: &str) -> Option<Vec<(&str, String)>> {
    let mut fields: Vec<(&str, String)> = Vec::new();
    for line in text.lines() {
        if line.len() > LONGEST_LINE {
            return None;
        }
        let tag = line.strip_prefix(':').and_then(|rest| rest.split_once(':'));
        if let Some((tag, value)) = tag.filter(|(tag, _)| (2..=3).contains(&tag.len())) {
            fields.push((tag, value.to_owned()));
        } else if let Some((_, value)) = fields.last_mut() {
            value.push('\n');
            value.push_str(line);
        } else if !line.trim().is_empty() {
            return None;
        }
    }
    Some(fields)
}

fn one(text: &str) -> Option<Statement> {
    let fields = fields(text)?;
    let only = |tags: &[&str]| {
        let mut found = fields.iter().filter(|(tag, _)| tags.contains(tag));
        let first = found.next().filter(|_| found.next().is_none())?;
        Some(first.1.trim())
    };
    let opening = balance(only(&["60F", "60M"])?)?;
    let entries = fields.iter().filter(|(tag, _)| *tag == "61");
    let entries = entries.map(|(_, text)| entry(text, opening.currency()));
    let number = only(&["28C", "28"])?;
    let number = number.split('/').next()?;
    Some(Statement {
        id: plain(only(&["20"])?, 35)?.to_owned(),
        number: Some(number.parse().ok()?),
        account: plain(only(&["25"])?, 35)?.to_owned(),
        opening,
        closing: balance(only(&["62F", "62M"])?)?,
        entries: entries.collect::<Option<_>>()?,
    })
}

/// The statements of an MT940 file, each of them ended by a line with a hyphen.
///
/// # Errors
/// Too long, unreadable, or a balance that is not the sum of its entries.
pub fn mt940(bytes: &[u8]) -> Result<Vec<Statement>, FormatFault> {
    let lines = bytes.split(|byte| *byte == b'\n').count();
    if bytes.len() > FILE_BYTES || lines > LINES {
        return Err(FormatFault::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| FormatFault::Unreadable)?;
    let text = text.replace("\r\n", "\n");
    let messages = text
        .split("\n-")
        .map(|message| message.trim_start_matches(['}', '\n']));
    // The header of the network stands in braces before the first field.
    let messages = messages.map(|message| match message.find("\n:20:") {
        Some(at) if message.starts_with('{') => message.get(at..).unwrap_or(""),
        _ => message,
    });
    let messages = messages.filter(|message| !message.trim().is_empty());
    let all = messages.map(one).collect::<Option<Vec<_>>>();
    let all = all.filter(|all| !all.is_empty());
    let all = all.ok_or(FormatFault::Unreadable)?;
    if !all.iter().all(Statement::adds_up) {
        return Err(FormatFault::Contradiction);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails loudly")]

    use super::*;

    const FILE: &str = "{1:F01}{4:\r\n:20:S1\r\n:25:XT001\r\n:28C:7/1\r\n:60F:C261231EUR100,00\r\n\
        :61:2612310102C12,50NTRFK1//B1\r\nmore\r\n:86:a text\r\n:61:270102RD0,5NTRFNONREF\r\n\
        :61:270102D213,00NMSCK2\r\n:62F:D270102EUR100,00\r\n-}";

    // Verifies: CNX-051.
    #[test]
    fn the_older_statement_gives_the_same_facts() {
        let read = mt940(FILE.as_bytes()).unwrap();
        let read = read.first().unwrap();
        assert_eq!(
            (read.id.as_str(), read.number, read.account.as_str()),
            ("S1", Some(7), "XT001")
        );
        assert_eq!(
            (read.opening.minor_units(), read.closing.minor_units()),
            (10_000, -10_000)
        );
        let [first, second, third] = read.entries.as_slice() else {
            panic!("three entries")
        };
        // The booking lies after the turn of the year of the value date.
        assert_eq!(
            (first.value_date.as_str(), first.booked_on.as_str()),
            ("2026-12-31", "2027-01-02")
        );
        assert_eq!(
            (first.references.as_slice(), first.external.as_deref()),
            (&["K1".to_owned()][..], Some("B1"))
        );
        assert_eq!(
            (second.side, second.reversal, second.amount.minor_units()),
            (Side::Credit, true, 50)
        );
        assert_eq!(second.references, [""; 0]);
        assert_eq!(third.side, Side::Debit);
    }

    #[test]
    fn a_wrong_sum_or_line_gives_nothing() {
        let with = |from: &str, to: &str| mt940(FILE.replace(from, to).as_bytes());
        assert_eq!(with("12,50", "12,51"), Err(FormatFault::Contradiction));
        for (from, to) in [
            ("D213,00", "X213,00"),
            ("12,50", "12.50"),
            ("12,50", "1250"),
            (":28C:7/1\r\n", ""),
            (":25:XT001", ":25:XT001\r\n:25:XT002"),
            ("C261231", "C261331"),
        ] {
            assert_eq!(with(from, to), Err(FormatFault::Unreadable), "{to}");
        }
        assert_eq!(mt940(b""), Err(FormatFault::Unreadable));
    }
}
