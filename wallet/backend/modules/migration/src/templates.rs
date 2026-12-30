// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The file templates (§2.3), version 1: strict CSV, checked values, no card numbers.

use std::collections::BTreeMap;

use kit_money::{Currency, Money};

/// The one template version that is delivered.
pub(crate) const VERSION: u32 = 1;

/// Object types in the order in which they are processed (§4), with their columns:
/// `name:kind`, `?` after the name for an optional one.
pub(crate) const TEMPLATES: [(&str, &str); 21] = [
    (
        "organisation",
        "source_key:key name:text telephone:phone identity_type:code identity_number:id birth_date:date address:text level:level evidence?:key",
    ),
    (
        "person",
        "source_key:key given_name:text family_name:text telephone:phone identity_type:code identity_number:id birth_date:date address:text level:level evidence?:key",
    ),
    (
        "relation",
        "source_key:key from_key:ref=person|organisation to_key:ref=person|organisation kind:code from_date:date",
    ),
    (
        "wallet",
        "source_key:key party_key:ref=person|organisation product:code currency:currency state:code opened_on:date",
    ),
    (
        "opening_balance",
        "source_key:key wallet_key:ref=wallet currency:currency available:amount held:amount as_of:date",
    ),
    (
        "payee",
        "source_key:key party_key:ref=person|organisation kind:code destination:key label:text",
    ),
    (
        "schedule",
        "source_key:key party_key:ref=person|organisation payee_key:ref=payee currency:currency amount:amount rule:code next_date:date",
    ),
    (
        "saved_biller",
        "source_key:key party_key:ref=person|organisation biller_code:code reference:key",
    ),
    (
        "limit",
        "source_key:key party_key:ref=person|organisation limit_code:code value:int until:date",
    ),
    (
        "consent",
        "source_key:key party_key:ref=person|organisation purpose:code version:int given_at:date proof_reference:key",
    ),
    (
        "agent",
        "source_key:key party_key:ref=person|organisation class:code",
    ),
    (
        "outlet",
        "source_key:key party_key:ref=person|organisation outlet_code:code location:text class:code",
    ),
    (
        "float",
        "source_key:key outlet_key:ref=outlet currency:currency amount:amount",
    ),
    (
        "merchant",
        "source_key:key party_key:ref=person|organisation merchant_code:code",
    ),
    (
        "shop",
        "source_key:key party_key:ref=person|organisation merchant_code:code shop_address:text",
    ),
    (
        "code_translation",
        "source_key:key old_code:old merchant_key:ref=merchant|shop till:code",
    ),
    (
        "card",
        "source_key:key party_key:ref=person|organisation processor_reference:key product:code state:code",
    ),
    (
        "loan",
        "source_key:key party_key:ref=person|organisation product:code currency:currency principal_rest:amount interest_due:amount schedule:schedule start:date",
    ),
    (
        "savings",
        "source_key:key party_key:ref=person|organisation kind:code currency:currency amount:amount start:date maturity:date terms:text",
    ),
    (
        "points",
        "source_key:key party_key:ref=person|organisation balance:int expiry:date",
    ),
    (
        "history",
        "source_key:key wallet_key:ref=wallet time:date type_text:text currency:currency amount:amount direction:code counterparty_masked:text old_reference:key",
    ),
];

/// The place of an object type in the order, its name and its columns.
pub(crate) fn template(object_type: &str) -> Option<(i16, &'static str, &'static str)> {
    let mut all = (0_i16..).zip(TEMPLATES);
    all.find(|(_, (name, _))| *name == object_type)
        .map(|(step, (name, columns))| (step, name, columns))
}

#[derive(Clone, Copy)]
pub(crate) struct Column {
    pub(crate) name: &'static str,
    pub(crate) kind: &'static str,
    /// For a reference: the object types that it may name, separated by `|`.
    pub(crate) to: &'static str,
    required: bool,
}

pub(crate) fn columns(spec: &'static str) -> impl Iterator<Item = Column> {
    spec.split(' ').filter_map(|one| {
        let (name, kind) = one.split_once(':')?;
        let (kind, to) = kind.split_once('=').unwrap_or((kind, ""));
        let required = !name.ends_with('?');
        let name = name.trim_end_matches('?');
        Some(Column {
            name,
            kind,
            to,
            required,
        })
    })
}

/// The rows of a CSV text: quoted fields with doubled quotes, no control characters. A text
/// that does not end with a line end was cut off.
pub(crate) fn csv(content: &[u8]) -> Option<Vec<Vec<String>>> {
    let text = core::str::from_utf8(content).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !text.ends_with('\n') {
        return None;
    }
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut closed) = (false, false);
    let mut signs = text.chars().peekable();
    while let Some(sign) = signs.next() {
        if quoted {
            match sign {
                '"' if signs.peek() == Some(&'"') => {
                    signs.next();
                    field.push('"');
                }
                '"' => (quoted, closed) = (false, true),
                c if c.is_control() && c != '\n' && c != '\r' => return None,
                c => field.push(c),
            }
            continue;
        }
        match sign {
            '"' if field.is_empty() && !closed => quoted = true,
            ',' => {
                row.push(core::mem::take(&mut field));
                closed = false;
            }
            '\r' if signs.peek() == Some(&'\n') => {}
            '\n' => {
                row.push(core::mem::take(&mut field));
                rows.push(core::mem::take(&mut row));
                closed = false;
            }
            c if c == '"' || c.is_control() || closed => return None,
            c => field.push(c),
        }
    }
    (!quoted && !rows.is_empty()).then_some(rows)
}

fn date(text: &str) -> bool {
    let shape = text.len() == 10
        && text.char_indices().all(|(at, c)| {
            if at == 4 || at == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        });
    let part = |from, to| text.get(from..to).and_then(|p: &str| p.parse::<u32>().ok());
    let (Some(year), Some(month), Some(day)) = (part(0, 4), part(5, 7), part(8, 10)) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    shape && day >= 1 && day <= days
}

fn word(text: &str, most: usize, more: &str) -> bool {
    !text.is_empty()
        && text.len() <= most
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
}

/// `date=amount` parts separated by `;`; gives their sum in minor units.
fn schedule(text: &str, currency: Currency) -> Option<i64> {
    text.split(';').try_fold(0_i64, |sum, part| {
        let (day, amount) = part.split_once('=')?;
        let amount = Money::from_decimal_text(currency, amount)
            .ok()?
            .minor_units();
        (date(day) && amount >= 0).then(|| sum.checked_add(amount))?
    })
}

/// The checked form of one value, or the reason why it is refused.
fn value(kind: &str, text: &str, currency: Option<Currency>) -> Result<String, &'static str> {
    let wrong = "wrong_type";
    let fits = match kind {
        "key" | "ref" | "old" => word(text, 64, "_.:-"),
        "id" => word(text, 40, "-/"),
        "code" => word(text, 40, "_"),
        "text" => text.len() <= 200 && text.chars().all(|c| !c.is_control()),
        "phone" => {
            let digits = text.strip_prefix('+').unwrap_or(text);
            (6..=15).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit())
        }
        "date" => date(text),
        "int" => text.parse::<u32>().is_ok(),
        "level" => matches!(text, "0" | "1" | "2" | "3"),
        "currency" => Currency::parse(text).is_ok(),
        "schedule" => currency.and_then(|c| schedule(text, c)).is_some(),
        "amount" => {
            if text.starts_with('-') {
                return Err("negative_balance");
            }
            let currency = currency.ok_or(wrong)?;
            let money = Money::from_decimal_text(currency, text).map_err(|_| wrong)?;
            return Ok(money.minor_units().to_string());
        }
        _ => false,
    };
    fits.then(|| text.to_owned()).ok_or(wrong)
}

/// One data line: the values that passed and the fields that are wrong. A line with a wrong
/// field is never used; its values only tell which other lines repeat it.
pub(crate) type Checked = (
    BTreeMap<&'static str, String>,
    Vec<(&'static str, &'static str)>,
);

/// The data lines of a file with their line numbers; `Err` blocks the whole file.
pub(crate) fn lines(
    spec: &'static str,
    content: &[u8],
) -> Result<Vec<(i32, Checked)>, (&'static str, &'static str)> {
    let rows = csv(content).ok_or(("file", "unreadable"))?;
    let mut rows = rows.into_iter();
    let header = rows.next().ok_or(("file", "unreadable"))?;
    let known: Vec<Column> = columns(spec).collect();
    let unknown = header.iter().any(|h| !known.iter().any(|c| c.name == h));
    let twice = (1..)
        .zip(&header)
        .any(|(at, h)| header.iter().skip(at).any(|o| o == h));
    if unknown || twice {
        // The header is not repeated: it may hold personal values.
        return Err(("header", "unknown_column"));
    }
    if let Some(missing) = known
        .iter()
        .find(|c| c.required && !header.iter().any(|h| h == c.name))
    {
        return Err((missing.name, "missing_column"));
    }
    Ok((2_i32..)
        .zip(rows)
        .map(|(at, row)| (at, line(&known, &header, &row)))
        .collect())
}

fn line(known: &[Column], header: &[String], row: &[String]) -> Checked {
    if row.len() != header.len() {
        return (BTreeMap::new(), vec![("line", "wrong_type")]);
    }
    let cell = |name: &str| {
        let found = header.iter().zip(row).find(|(h, _)| h.as_str() == name);
        found.map_or("", |(_, v)| v.as_str())
    };
    let currency = Currency::parse(cell("currency")).ok();
    let (mut values, mut wrong) = (BTreeMap::new(), Vec::new());
    for column in known {
        let text = cell(column.name);
        if text.is_empty() {
            if column.required {
                wrong.push((column.name, "missing_field"));
            }
            continue;
        }
        match value(column.kind, text, currency) {
            Ok(value) => {
                values.insert(column.name, value);
            }
            Err(reason) => wrong.push((column.name, reason)),
        }
    }
    // MIG-036: the schedule adds up to the rest.
    if let (Some(plan), Some(rest), Some(currency)) = (
        values.get("schedule"),
        values.get("principal_rest"),
        currency,
    ) && schedule(plan, currency).map(|sum| sum.to_string()).as_ref() != Some(rest)
    {
        wrong.push(("schedule", "schedule_differs"));
    }
    (values, wrong)
}

/// The longest run of digits, where one space or `-` between two digits does not end it.
fn digit_runs(text: &str) -> impl Iterator<Item = Vec<u32>> {
    let mut runs = vec![Vec::new()];
    let mut gap = false;
    for sign in text.chars() {
        match (sign.to_digit(10), runs.last_mut()) {
            (Some(digit), Some(run)) => {
                run.push(digit);
                gap = false;
            }
            (None, Some(run)) if (sign == ' ' || sign == '-') && !gap && !run.is_empty() => {
                gap = true;
            }
            _ => runs.push(Vec::new()),
        }
    }
    runs.into_iter()
}

/// The check digit of card numbers.
fn luhn(digits: &[u32]) -> bool {
    let weighted = digits.iter().rev().zip([false, true].into_iter().cycle());
    // Above nine, nine is taken off: the sum of the two digits of the double.
    let sum: u32 = weighted
        .map(|(d, double)| match (double, d.saturating_mul(2)) {
            (false, _) => *d,
            (true, two) if two > 9 => two.saturating_sub(9),
            (true, two) => two,
        })
        .fold(0, u32::wrapping_add);
    sum.is_multiple_of(10)
}

/// Whether a content holds what can be a full card number (MIG-035). In a card file every
/// run of 12 digits counts; elsewhere a number that passes the check digit, in free text.
pub(crate) fn has_card_number(object_type: &str, content: &[u8]) -> bool {
    let text = String::from_utf8_lossy(content);
    if object_type == "card" {
        return digit_runs(&text).any(|run| run.len() >= 12);
    }
    let card =
        |text: &str| digit_runs(text).any(|run| (13..=19).contains(&run.len()) && luhn(&run));
    let (Some(rows), Some((_, _, spec))) = (csv(content), template(object_type)) else {
        return card(&text);
    };
    let free: Vec<&str> = columns(spec)
        .filter(|c| c.kind == "text")
        .map(|c| c.name)
        .collect();
    let mut rows = rows.into_iter();
    let header = rows.next().unwrap_or_default();
    rows.any(|row| {
        header.iter().zip(&row).any(|(name, cell)| {
            (free.contains(&name.as_str()) || !columns(spec).any(|c| c.name == name)) && card(cell)
        })
    })
}
