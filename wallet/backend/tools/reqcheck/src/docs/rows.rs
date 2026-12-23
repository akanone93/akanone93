// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requirement rows and acceptance examples.

use super::Documents;
use super::table::Table;
use crate::checks::Finding;

/// One requirement row.
#[derive(Debug, Clone)]
pub struct Row {
    /// Identifier, such as three letters, a hyphen and three digits.
    pub id: String,
    /// The requirement sentence.
    pub text: String,
    /// Verification codes as written.
    pub codes: Vec<String>,
    /// Risk as written.
    pub risk: String,
    /// Status as written.
    pub status: String,
    /// File of the row.
    pub file: String,
    /// Line of the row.
    pub line: usize,
}

/// One acceptance example.
#[derive(Debug, Clone)]
pub struct Example {
    /// Identifier with the letter after `/`.
    pub id: String,
    /// File of the example.
    pub file: String,
    /// Line of the example.
    pub line: usize,
}

/// Whether the text is three capital letters, a hyphen and three digits.
#[must_use]
pub fn is_id(text: &str) -> bool {
    text.split_once('-').is_some_and(|(prefix, number)| {
        prefix.len() == 3
            && prefix.bytes().all(|b| b.is_ascii_uppercase())
            && number.len() == 3
            && number.bytes().all(|b| b.is_ascii_digit())
    })
}

/// Whether the text is a requirement ID followed by `/` and small letters.
#[must_use]
pub fn is_example_id(text: &str) -> bool {
    text.split_once('/').is_some_and(|(id, letter)| {
        is_id(id) && !letter.is_empty() && letter.bytes().all(|b| b.is_ascii_lowercase())
    })
}

fn unticked(cell: &str) -> &str {
    cell.strip_prefix('`')
        .and_then(|c| c.strip_suffix('`'))
        .unwrap_or(cell)
}

pub(super) fn collect(path: &str, table: &Table, docs: &mut Documents) {
    for (line, cells) in &table.rows {
        let Some(first) = cells.first().map(|c| unticked(c)) else {
            continue;
        };
        if is_example_id(first) {
            docs.examples.push(Example {
                id: first.to_owned(),
                file: path.to_owned(),
                line: *line,
            });
        } else if is_id(first) {
            row(path, *line, first, cells, docs);
        }
    }
}

fn row(path: &str, line: usize, id: &str, cells: &[String], docs: &mut Documents) {
    let [_, text, codes, risk, status] = cells else {
        docs.unreadable.push(Finding::new(
            "RC-02",
            path,
            line,
            id,
            "write the row with exactly the columns ID, Requirement, Verify, Risk, Status",
        ));
        return;
    };
    docs.rows.push(Row {
        id: id.to_owned(),
        text: text.clone(),
        codes: codes.split(',').map(|c| c.trim().to_owned()).collect(),
        risk: risk.clone(),
        status: status.clone(),
        file: path.to_owned(),
        line,
    });
}
