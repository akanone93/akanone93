// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lines, fenced blocks, headings and tables of a markdown file.

/// The lines of a text with their numbers, without fenced blocks.
pub fn prose(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut fenced = false;
    (1_usize..).zip(text.lines()).filter(move |(_, line)| {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            return false;
        }
        !fenced
    })
}

/// A table with its header cells and its rows.
#[derive(Debug)]
pub struct Table {
    /// Text of the last `##` heading before the table, without its number.
    pub section: String,
    /// Line of the header.
    pub line: usize,
    /// Header cells.
    pub header: Vec<String>,
    /// Line number and cells of each row.
    pub rows: Vec<(usize, Vec<String>)>,
}

impl Table {
    /// Whether the header begins with these cells.
    #[must_use]
    pub fn starts(&self, cells: &[&str]) -> bool {
        cells.len() <= self.header.len() && cells.iter().zip(&self.header).all(|(a, b)| a == b)
    }
}

/// The cells of a table line; `\|` does not separate cells.
#[must_use]
pub fn cells(line: &str) -> Vec<String> {
    let body = line.trim();
    let body = body.strip_prefix('|').unwrap_or(body);
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for c in body.chars() {
        if c == '|' && !escaped {
            cells.push(cell.trim().to_owned());
            cell.clear();
        } else {
            cell.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    if !cell.trim().is_empty() {
        cells.push(cell.trim().to_owned());
    }
    cells
}

/// A heading of the second level without `##` and without its number.
#[must_use]
pub fn section_name(line: &str) -> Option<String> {
    let title = line.strip_prefix("## ")?;
    let title = title.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    Some(title.trim().to_owned())
}

/// All tables of a text.
#[must_use]
pub fn tables(text: &str) -> Vec<Table> {
    let mut tables: Vec<Table> = Vec::new();
    let mut section = String::new();
    let mut open = 0_usize;
    for (number, line) in prose(text) {
        if line.starts_with('|') && number == open {
            if let Some(table) = tables.last_mut() {
                let row = cells(line);
                if !row.iter().all(|c| c.chars().all(|x| x == '-' || x == ':')) {
                    table.rows.push((number, row));
                }
            }
            open = number.saturating_add(1);
        } else if line.starts_with('|') {
            tables.push(Table {
                section: section.clone(),
                line: number,
                header: cells(line),
                rows: Vec::new(),
            });
            open = number.saturating_add(1);
        } else if let Some(name) = section_name(line) {
            section = name;
        }
    }
    tables
}

/// The texts between backticks.
pub fn ticked(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}
