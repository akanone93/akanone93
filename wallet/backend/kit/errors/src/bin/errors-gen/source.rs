// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reads the module map and the error tables. Whatever cannot be read for certain is refused
//! with file and line.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::lists::{self, Listed};

/// One row of an error table.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Row {
    pub(crate) code: String,
    #[serde(skip)]
    pub(crate) number: u16,
    pub(crate) reason: String,
    pub(crate) when: String,
    /// The English text for the customer; absent where the table has a dash.
    pub(crate) customer: Option<String>,
    /// What stands after the dash, for staff pages.
    pub(crate) note: Option<String>,
    /// Whether the cell for the customer describes a text instead of giving it.
    pub(crate) described: bool,
    /// The values that the text needs.
    pub(crate) values: Vec<Listed>,
    /// Whether the code only raises an alarm and never leaves a program by name.
    pub(crate) alarm: bool,
    /// Whether the code is only for an unknown outcome.
    #[serde(skip)]
    pub(crate) unknown: bool,
}

impl Row {
    /// The English text for a person; nothing where the table only describes it.
    pub(crate) fn fallback(&self) -> Option<&str> {
        self.customer.as_deref().filter(|_| !self.described)
    }
}

/// The errors of one module.
#[derive(Debug, serde::Serialize)]
#[expect(
    clippy::struct_field_names,
    reason = "the field name is the key in the JSON file"
)]
pub(crate) struct Module {
    pub(crate) module: String,
    pub(crate) range: (u16, u16),
    pub(crate) errors: Vec<Row>,
}

const HEADER: [&str; 4] = ["Code", "Reason", "When", "Customer sees"];
const GENERAL: &str = "general";
/// What a cell says when the code only raises an alarm.
const ALARM: &str = "(alarm)";

/// The cells of a table line, or nothing if the line is no closed table line.
fn cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    let shielded = inner.replace("\\|", "\u{1}");
    let cells = shielded.split('|');
    Some(cells.map(|c| c.trim().replace('\u{1}', "|")).collect())
}

/// Replaces each link of a cell by its text, since its path holds only in the source.
fn without_links(cell: &str) -> String {
    let mut out = String::new();
    let mut rest = cell;
    while let Some((before, after)) = rest.split_once("](") {
        let Some((head, label)) = before.rsplit_once('[') else {
            break;
        };
        let Some((_, tail)) = after.split_once(')') else {
            break;
        };
        out.push_str(head);
        out.push_str(label);
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn number_of(code: &str) -> Option<u16> {
    let digits = code.strip_prefix("`WLT-")?.strip_suffix('`')?;
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn reason_of(cell: &str) -> Option<&str> {
    let name = cell.strip_prefix('`')?.strip_suffix('`')?;
    let allowed = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_';
    let first = name.bytes().next()?.is_ascii_uppercase();
    (first && name.bytes().all(allowed)).then_some(name)
}

fn row(line: &str) -> Result<Row, &'static str> {
    let cells = cells(line).ok_or("unreadable row")?;
    let [code, reason, when, customer] = cells.as_slice() else {
        return Err("a row needs four cells");
    };
    let number = number_of(code).ok_or("the code is not `WLT-NNNN`")?;
    let reason = reason_of(reason).ok_or("the reason is not a name in capitals")?;
    if when.is_empty() || customer.is_empty() {
        return Err("missing text");
    }
    let (customer, note) = match customer.strip_prefix('—') {
        Some(rest) => (None, Some(without_links(rest.trim()))),
        None => (Some(without_links(customer)), None),
    };
    Ok(Row {
        code: format!("WLT-{number:04}"),
        number,
        reason: reason.to_owned(),
        when: without_links(when),
        customer,
        alarm: note.as_deref() == Some(ALARM),
        note: note.filter(|text| !text.is_empty()),
        described: false,
        values: Vec::new(),
        unknown: false,
    })
}

/// The rows of all error tables of one file, each with its line number.
pub(crate) fn rows(file: &str, text: &str) -> Result<Vec<(usize, Row)>, String> {
    let mut found = Vec::new();
    let mut in_table = false;
    for (line, content) in (1_usize..).zip(text.lines()) {
        let at = |fault: &str| format!("{file}:{line}: {fault}");
        let first = cells(content);
        let start = content.trim_start();
        let barred = start.starts_with('|');
        if first.as_ref().is_some_and(|c| c.iter().eq(HEADER.iter())) {
            in_table = true;
        } else if in_table && barred {
            if !content.chars().all(|c| "|-: ".contains(c)) {
                found.push((line, row(content).map_err(at)?));
            }
        } else if in_table && !start.is_empty() {
            // Readers of the document see such a line as a row of the table.
            return Err(at("a row without its first bar"));
        } else {
            in_table = false;
            let first = start.trim_start_matches('|').trim_start();
            if first.starts_with("`WLT-") && content.contains('|') {
                return Err(at("a code outside an error table"));
            }
        }
    }
    Ok(found)
}

fn range_of(cell: &str) -> Option<(u16, u16)> {
    let (low, high) = cell.split_once('–')?;
    Some((low.parse().ok()?, high.parse().ok()?))
}

/// The range of each module, as the module map gives it.
pub(crate) fn ranges(map: &str) -> Result<BTreeMap<String, (u16, u16)>, String> {
    let mut ranges = BTreeMap::new();
    for (line, content) in (1_usize..).zip(map.lines()) {
        let at = |fault: &str| format!("docs/module-map.md:{line}: {fault}");
        let found = if let Some(rest) = content.strip_prefix("General errors use ") {
            let mut codes = rest.split('`').filter_map(|p| p.strip_prefix("WLT-"));
            let low = codes.next().and_then(|c| c.parse().ok());
            let high = codes.next().and_then(|c| c.parse().ok());
            let range = low
                .zip(high)
                .ok_or_else(|| at("unreadable general range"))?;
            Some((GENERAL.to_owned(), range))
        } else {
            let cells = cells(content).unwrap_or_default();
            let name = cells.first().and_then(|c| {
                let (_, path) = c.split_once("](modules/")?;
                path.strip_suffix(".md)")
            });
            let range = cells.iter().find_map(|c| range_of(c));
            name.zip(range).map(|(n, r)| (n.to_owned(), r))
        };
        if let Some((name, range)) = found
            && ranges.insert(name, range).is_some()
        {
            return Err(at("a second range for this module"));
        }
    }
    Ok(ranges)
}

/// Builds the register and refuses double codes, double reasons within a module, codes outside
/// the range and modules without a range or without errors.
pub(crate) fn assemble(
    ranges: &BTreeMap<String, (u16, u16)>,
    sources: &[(String, String, String)],
) -> Result<Vec<Module>, String> {
    let mut codes = BTreeMap::new();
    let mut register = Vec::new();
    for (module, file, text) in sources {
        let Some(&range) = ranges.get(module) else {
            return Err(format!("{file}:1: no range in the module map"));
        };
        let mut reasons = BTreeSet::new();
        let mut errors = Vec::new();
        for (line, row) in rows(file, text)? {
            let at = |fault: String| format!("{file}:{line}: {fault}");
            if row.number < range.0 || row.number > range.1 {
                return Err(at(format!("{} is outside the module's range", row.code)));
            }
            if let Some(first) = codes.insert(row.number, format!("{file}:{line}")) {
                return Err(at(format!("{} is already used at {first}", row.code)));
            }
            if !reasons.insert(row.reason.clone()) {
                return Err(at(format!("reason {} is used twice", row.reason)));
            }
            errors.push(row);
        }
        if errors.is_empty() {
            return Err(format!("{file}:1: no error table"));
        }
        errors.sort_by_key(|row| row.number);
        let module = module.clone();
        register.push(Module {
            module,
            range,
            errors,
        });
    }
    if let Some(missing) = ranges
        .keys()
        .find(|n| !register.iter().any(|m| m.module == **n))
    {
        return Err(format!("docs/module-map.md:1: no document for {missing}"));
    }
    register.sort_by_key(|module| module.range);
    Ok(register)
}

fn load(root: &Path, file: &str) -> Result<String, String> {
    fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))
}

/// Reads the whole register from the documents under the wallet folder.
pub(crate) fn read(root: &Path) -> Result<Vec<Module>, String> {
    let ranges = ranges(&load(root, "docs/module-map.md")?)?;
    let general = "docs/contracts/errors.md";
    let mut sources = vec![(GENERAL.to_owned(), general.to_owned(), load(root, general)?)];
    let folder = root.join("docs/modules");
    let fault = |e: std::io::Error| format!("docs/modules: {e}");
    for entry in fs::read_dir(folder).map_err(fault)? {
        let path = entry.map_err(fault)?.path();
        if path.extension().is_none_or(|x| x != "md") {
            continue;
        }
        let name = path.file_stem().and_then(|s| s.to_str());
        let name = name.ok_or("docs/modules: unreadable file name")?.to_owned();
        let file = format!("docs/modules/{name}.md");
        let text = load(root, &file)?;
        sources.push((name, file, text));
    }
    sources.sort();
    let mut register = assemble(&ranges, &sources)?;
    for list in [lists::UNKNOWN, lists::DESCRIPTIONS, lists::VALUES] {
        let text = load(root, &format!("backend/kit/errors/register/{list}"))?;
        lists::apply(&mut register, list, &text)?;
    }
    lists::check_descriptions(&register)?;
    Ok(register)
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
