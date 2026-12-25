// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The lines of all files of a run, and the rules between them (MIG-010, MIG-012).

use std::collections::{BTreeMap, BTreeSet};

use kit_money::Currency;

use crate::secrets::{Keys, hex};
use crate::templates::{TEMPLATES, columns, lines, template};

/// One data line, or with line 0 a file that could not be read.
pub(crate) struct Line {
    pub(crate) step: i16,
    pub(crate) object_type: &'static str,
    pub(crate) spec: &'static str,
    pub(crate) number: i32,
    pub(crate) values: BTreeMap<&'static str, String>,
    pub(crate) wrong: Vec<(&'static str, &'static str)>,
    pub(crate) key: String,
    pub(crate) content: String,
}

impl Line {
    pub(crate) fn valid(&self) -> bool {
        self.wrong.is_empty()
    }

    pub(crate) fn value(&self, name: &str) -> &str {
        self.values.get(name).map_or("", String::as_str)
    }

    pub(crate) fn person(&self) -> bool {
        matches!(self.object_type, "person" | "organisation")
    }

    /// What a line adds to a control sum of savings or points (MIG-038).
    pub(crate) fn control(&self) -> Option<(String, i64)> {
        match self.object_type {
            "savings" => {
                let code = format!("savings_{}", self.value("currency").to_lowercase());
                Some((code, self.value("amount").parse().ok()?))
            }
            "points" => Some(("points".to_owned(), self.value("balance").parse().ok()?)),
            _ => None,
        }
    }

    /// Currency and balance of a valid opening balance line: available plus held.
    pub(crate) fn balance(&self) -> Option<(Currency, i64, i64)> {
        let currency = Currency::parse(self.value("currency")).ok()?;
        let available: i64 = self.value("available").parse().ok()?;
        let held: i64 = self.value("held").parse().ok()?;
        Some((currency, available.checked_add(held)?, held))
    }
}

pub(crate) fn key_of(keys: &Keys, object_type: &str, source_key: &str) -> String {
    hex(&keys.mark("key", &[object_type.as_bytes(), source_key.as_bytes()]))
}

/// The targets that the references of a line may name, as object type and key.
pub(crate) fn references<'a>(
    keys: &'a Keys,
    line: &'a Line,
) -> impl Iterator<Item = (&'static str, Vec<(&'static str, String)>)> + 'a {
    columns(line.spec)
        .filter(|c| c.kind == "ref")
        .map(move |column| {
            let source = line.value(column.name);
            let to = column.to.split('|');
            (
                column.name,
                to.map(|t| (t, key_of(keys, t, source))).collect(),
            )
        })
}

/// Reads the files in the order of §4. A file that is absent or unreadable is one line 0.
pub(crate) fn read(
    keys: &Keys,
    wanted: &str,
    files: &BTreeMap<String, Result<Vec<u8>, &'static str>>,
) -> Vec<Line> {
    let mut all = Vec::new();
    for (step, (object_type, spec)) in (0_i16..).zip(TEMPLATES) {
        if !wanted.split(',').any(|t| t == object_type) {
            continue;
        }
        let empty = |number, key| Line {
            step,
            object_type,
            spec,
            number,
            values: BTreeMap::new(),
            wrong: Vec::new(),
            key,
            content: String::new(),
        };
        let other = |line: i32| {
            let number = line.to_string();
            hex(&keys.mark("line", &[object_type.as_bytes(), number.as_bytes()]))
        };
        let file = files
            .get(object_type)
            .map_or(Err(("file", "missing")), |content| {
                content.as_ref().map_err(|reason| ("file", *reason))
            });
        let read = file.and_then(|content| lines(spec, content));
        match read {
            Err(wrong) => {
                let mut blocked = empty(0, other(0));
                blocked.wrong.push(wrong);
                all.push(blocked);
            }
            Ok(rows) => all.extend(rows.into_iter().map(|(number, (values, wrong))| {
                let key = match values.get("source_key") {
                    Some(source) => key_of(keys, object_type, source),
                    None => other(number),
                };
                let mut line = empty(number, key);
                if wrong.is_empty() {
                    let parts: Vec<&[u8]> = core::iter::once(object_type)
                        .chain(values.iter().flat_map(|(k, v)| [*k, v.as_str()]))
                        .map(str::as_bytes)
                        .collect();
                    line.content = hex(&keys.mark("content", &parts));
                }
                line.values = values;
                line.wrong = wrong;
                line
            })),
        }
    }
    all
}

/// Rejects every line of a group that shares a value.
fn once_only(
    lines: &mut [Line],
    field: &'static str,
    reason: &'static str,
    group: impl Fn(&Line) -> Option<String>,
) {
    let mut seen: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (at, line) in lines.iter().enumerate() {
        if let Some(value) = group(line).filter(|v| line.number > 0 && !v.is_empty()) {
            seen.entry(value).or_default().push(at);
        }
    }
    let twice: BTreeSet<usize> = seen
        .into_values()
        .filter(|a| a.len() > 1)
        .flatten()
        .collect();
    for (at, line) in lines.iter_mut().enumerate() {
        if twice.contains(&at) {
            line.wrong.push((field, reason));
        }
    }
}

/// Telephone and identity number as they are compared.
pub(crate) fn identity(line: &Line) -> String {
    let number: String = line
        .value("identity_number")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    format!("{}:{number}", line.value("identity_type"))
}

pub(crate) fn telephone(line: &Line) -> String {
    line.value("telephone").trim_start_matches('+').to_string()
}

/// Source keys, wallets, codes, identity numbers and telephones occur once in the files.
pub(crate) fn duplicates(lines: &mut [Line]) {
    once_only(lines, "source_key", "reference_invalid", |l| {
        Some(format!("{}:{}", l.step, l.key))
    });
    once_only(lines, "wallet_key", "reference_invalid", |l| {
        (l.object_type == "opening_balance").then(|| l.value("wallet_key").to_string())
    });
    once_only(lines, "old_code", "reference_invalid", |l| {
        (l.object_type == "code_translation").then(|| l.value("old_code").to_string())
    });
    once_only(lines, "identity_number", "contradicting", |l| {
        (l.person() && !l.value("identity_number").is_empty()).then(|| identity(l))
    });
    once_only(lines, "telephone", "contradicting", |l| {
        (l.person() && !l.value("telephone").is_empty()).then(|| telephone(l))
    });
}

/// A reference names exactly one object: a line of this run that passed, or one taken over
/// before. A key that is both a person and an organisation names neither. A balance or an
/// entry of history also has the currency of its wallet.
pub(crate) fn resolve(keys: &Keys, lines: &mut [Line], before: &BTreeSet<(String, String)>) {
    let mut present = before.clone();
    let mut currencies: BTreeMap<String, String> = BTreeMap::new();
    for line in lines.iter_mut() {
        if !line.valid() {
            continue;
        }
        let mut missing: Vec<(&'static str, &'static str)> = references(keys, line)
            .filter(|(_, to)| {
                let named = to
                    .iter()
                    .filter(|(t, k)| present.contains(&((*t).into(), k.clone())));
                named.count() != 1
            })
            .map(|(field, _)| (field, "reference_invalid"))
            .collect();
        if matches!(line.object_type, "opening_balance" | "history") {
            let wallet = key_of(keys, "wallet", line.value("wallet_key"));
            let other = currencies.get(&wallet);
            if other.is_some_and(|c| c != line.value("currency")) {
                missing.push(("currency", "currency_differs"));
            }
        }
        line.wrong.extend(missing);
        if line.valid() {
            present.insert((line.object_type.into(), line.key.clone()));
            if line.object_type == "wallet" {
                currencies.insert(line.key.clone(), line.value("currency").to_string());
            }
        }
    }
}

/// The date so many months before this one; a day that a month may not have becomes 28.
fn months_before(today: &str, months: u32) -> Option<String> {
    let part = |from, to| today.get(from..to).and_then(|p| p.parse::<u32>().ok());
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let all = year
        .checked_mul(12)?
        .checked_add(month.checked_sub(1)?)?
        .checked_sub(months)?;
    let (year, month) = (all / 12, (all % 12).checked_add(1)?);
    Some(format!("{year:04}-{month:02}-{:02}", day.min(28)))
}

/// MIG-037: a file of history reaches back `migration.historyMonths` when a wallet of the
/// run is that old. A file that does not is refused as a whole.
pub(crate) fn history_reaches(keys: &Keys, lines: &mut Vec<Line>, today: &str, months: u32) {
    let Some(since) = months_before(today, months.clamp(13, 84)) else {
        return;
    };
    let dated = |kind: &str, field: &str| {
        lines
            .iter()
            .any(|l| l.valid() && l.object_type == kind && l.value(field) <= since.as_str())
    };
    if !dated("wallet", "opened_on") || dated("history", "time") {
        return;
    }
    let Some((step, object_type, spec)) = template("history") else {
        return;
    };
    if lines.iter().any(|l| l.object_type == object_type) {
        lines.push(Line {
            step,
            object_type,
            spec,
            number: 0,
            values: BTreeMap::new(),
            wrong: vec![("time", "history_short")],
            key: hex(&keys.mark("line", &[object_type.as_bytes(), b"0"])),
            content: String::new(),
        });
    }
}
