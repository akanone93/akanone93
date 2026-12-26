// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small strict reader of the template file. The file is input of an attacker: it is
//! bounded before it is read, and what the reader does not know it refuses.

use kit_money::{Currency, Money};

use crate::RawLine;

const HEADER: &str = "account,name,amount,currency,reference";
pub(crate) const LONGEST_LINE: usize = 1_000;
const MOST_FAULTS: usize = 10;

/// The lines of a file that could be read.
pub(crate) struct Sheet {
    pub(crate) lines: Vec<RawLine>,
    /// The currency of the first line that names one; all others must name the same.
    pub(crate) currency: Currency,
    /// The largest amount, which the ceiling of the creator is checked against.
    pub(crate) largest: i64,
}

/// A text that a spreadsheet would read as a formula gets an apostrophe in front, which a
/// spreadsheet does not show (BUS-032).
pub(crate) fn harmless(cell: &str) -> String {
    let starts = |c: char| {
        matches!(
            c,
            '=' | '+' | '-' | '@' | '\u{ff1d}' | '\u{ff0b}' | '\u{ff0d}' | '\u{ff20}'
        )
    };
    if cell.trim_start().starts_with(starts) {
        format!("'{cell}")
    } else {
        cell.to_owned()
    }
}

/// The cells of one line, or nothing where the quoting is not clean.
pub(crate) fn cells(line: &str, separator: char) -> Option<Vec<String>> {
    let mut all = Vec::new();
    let mut rest = line.chars().peekable();
    loop {
        let mut cell = String::new();
        if rest.peek() == Some(&'"') {
            rest.next();
            loop {
                match rest.next()? {
                    '"' if rest.peek() == Some(&'"') => {
                        rest.next();
                        cell.push('"');
                    }
                    '"' => break,
                    other => cell.push(other),
                }
            }
            if rest.peek().is_some_and(|c| *c != separator) {
                return None;
            }
        } else {
            while let Some(other) = rest.peek().copied().filter(|c| *c != separator) {
                if other == '"' {
                    return None;
                }
                cell.push(other);
                rest.next();
            }
        }
        all.push(cell);
        if rest.next().is_none() {
            return Some(all);
        }
    }
}

/// Digits with at most the decimals of the currency; above zero.
pub(crate) fn amount(text: &str, currency: Currency) -> Option<i64> {
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let decimals = usize::from(currency.decimals());
    if whole.is_empty() || !digits(whole) || !digits(part) || part.len() > decimals {
        return None;
    }
    let units: i64 = format!("{whole}{part:0<decimals$}").parse().ok()?;
    (units > 0).then_some(units)
}

/// The number of rows below the header.
pub(crate) fn rows(bytes: &[u8]) -> usize {
    let breaks = bytes.split(|b| *b == b'\n').count().saturating_sub(1);
    let open = usize::from(!bytes.ends_with(b"\n") && !bytes.is_empty());
    breaks.saturating_add(open).saturating_sub(1)
}

/// The five values of one line: account, name, amount, currency, reference.
pub(crate) type Fields = [String; 5];

fn one(row: u32, found: Fields, currency: &mut Option<Currency>) -> Option<RawLine> {
    let [account, name, sum, code, reference] = found;
    let plain =
        |t: &str, most: usize| t.chars().count() <= most && !t.chars().any(char::is_control);
    let fits = plain(&account, 64) && plain(&name, 140) && plain(&reference, 35);
    if account.is_empty() || !fits || !plain(&sum, 30) || !plain(&code, 3) {
        return None;
    }
    let named = Currency::parse(&code).ok();
    let first = currency.or(named);
    *currency = first;
    let units = named
        .filter(|c| Some(*c) == first)
        .and_then(|c| amount(&sum, c).map(|units| Money::new(c, units)));
    Some(RawLine {
        row,
        account,
        name: harmless(&name),
        reference: harmless(&reference),
        amount: units,
    })
}

/// Makes the sheet of the lines of a file, or names its first faulty rows. A total that no
/// number can hold makes the file unreadable.
pub(crate) fn sheet(all: impl Iterator<Item = (u32, Option<Fields>)>) -> Result<Sheet, Vec<u32>> {
    let (mut lines, mut faults, mut currency) = (Vec::new(), Vec::new(), None);
    let (mut total, mut largest) = (0_i64, 0_i64);
    for (row, found) in all {
        let Some(read) = found.and_then(|found| one(row, found, &mut currency)) else {
            faults.push(row);
            if faults.len() == MOST_FAULTS {
                break;
            }
            continue;
        };
        let units = read.amount.map_or(0, Money::minor_units);
        total = total.checked_add(units).ok_or_else(|| vec![row])?;
        largest = largest.max(units);
        lines.push(read);
    }
    match currency {
        Some(currency) if faults.is_empty() => Ok(Sheet {
            lines,
            currency,
            largest,
        }),
        _ => Err(faults),
    }
}

const COLUMNS: [&str; 5] = ["account", "name", "amount", "currency", "reference"];

/// Where each of the five columns stands in the header of a spreadsheet.
fn columns(header: &str, separator: char) -> Option<[usize; 5]> {
    let named = cells(header, separator).filter(|named| named.len() == COLUMNS.len())?;
    let mut places = [0; 5];
    for (place, column) in places.iter_mut().zip(COLUMNS) {
        *place = named
            .iter()
            .position(|cell| cell.trim().eq_ignore_ascii_case(column))?;
    }
    Some(places)
}

fn fields(line: &str, separator: char, places: [usize; 5]) -> Option<Fields> {
    let found = cells(line, separator).filter(|f| line.len() <= LONGEST_LINE && f.len() == 5)?;
    Some(places.map(|place| found.get(place).cloned().unwrap_or_default()))
}

/// Reads the own template, or the CSV as a spreadsheet writes it: a byte order mark, comma or
/// semicolon, the columns in any order and empty rows. A decimal comma is no amount.
pub(crate) fn read(bytes: &[u8], spreadsheet: bool) -> Result<Sheet, Vec<u32>> {
    let mut text = core::str::from_utf8(bytes).map_err(|_| vec![1_u32])?;
    if spreadsheet {
        text = text.strip_prefix('\u{feff}').unwrap_or(text);
    }
    let mut all = text
        .split_terminator('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line));
    let header = all.next().ok_or_else(|| vec![1_u32])?;
    let separator = if spreadsheet && header.contains(';') {
        ';'
    } else {
        ','
    };
    let places = if spreadsheet {
        columns(header, separator)
    } else {
        (header == HEADER).then_some([0, 1, 2, 3, 4])
    };
    let places = places.ok_or_else(|| vec![1_u32])?;
    let empty = move |line: &str| spreadsheet && line.chars().all(|c| c == separator || c == ' ');
    let found = (2_u32..).zip(all).filter(|(_, line)| !empty(line));
    sheet(found.map(|(row, line)| (row, fields(line, separator, places))))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        reason = "a test may stop at a broken answer"
    )]

    use super::{harmless, read, rows};

    fn table(body: &str) -> String {
        format!("account,name,amount,currency,reference\n{body}")
    }

    // Verifies: BUS-032. Example: BUS-032/a.
    #[test]
    fn a_formula_is_made_harmless_and_other_text_stays() {
        assert_eq!(harmless("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        for cell in ["+1", "-1", "@a", "  =1", "\u{ff1d}1"] {
            assert_eq!(harmless(cell), format!("'{cell}"));
        }
        assert_eq!(harmless("Shop = good"), "Shop = good");
    }

    // Verifies: BUS-031.
    #[test]
    fn what_the_reader_does_not_know_is_refused() {
        assert_eq!(read(b"name,account\n", false).err(), Some(vec![1]));
        assert_eq!(read(&[0xff], false).err(), Some(vec![1]));
        for bad in [
            "1,a,1,XAF\n",
            "1,a,1,XAF,r,more\n",
            "1,\"a,1,XAF,r\n",
            "1,a\tb,1,XAF,r\n",
        ] {
            assert_eq!(
                read(table(bad).as_bytes(), false).err(),
                Some(vec![2]),
                "{bad}"
            );
        }
        assert_eq!(read(table("").as_bytes(), false).err(), Some(Vec::new()));
        let huge = "1,a,9223372036854775807,XAF,r\n2,b,1,XAF,r\n";
        assert_eq!(read(table(huge).as_bytes(), false).err(), Some(vec![3]));
    }

    // Verifies: BUS-033.
    #[test]
    fn amounts_are_minor_units_and_a_bad_one_is_no_amount() {
        let text = table("1,\"A, B\",5,XAF,r\n2,b,0,XAF,r\n3,c,-1,XAF,r\n4,d,1,USD,r\n");
        let read = read(text.as_bytes(), false).ok().unwrap();
        let amounts: Vec<Option<i64>> = read
            .lines
            .iter()
            .map(|l| l.amount.map(kit_money::Money::minor_units))
            .collect();
        assert_eq!(amounts, [Some(5), None, None, None]);
        assert_eq!(read.largest, 5);
        assert_eq!(rows(text.as_bytes()), 4);
    }

    // Verifies: BUS-030, BUS-032.
    #[test]
    fn a_spreadsheet_may_reorder_columns_and_nothing_else() {
        let text = "\u{feff}Name;Account;Currency;Amount;Reference\r\n=B;a;XAF;7;r\r\n;;;;\r\n";
        let done = read(text.as_bytes(), true).ok().unwrap();
        assert_eq!(done.lines.len(), 1);
        assert_eq!((done.lines[0].name.as_str(), done.largest), ("'=B", 7));
        assert!(read(text.as_bytes(), false).is_err());
        let extra = "account,name,amount,currency,reference,fee\na,b,1,XAF,r,1\n";
        assert_eq!(read(extra.as_bytes(), true).err(), Some(vec![1]));
    }
}
