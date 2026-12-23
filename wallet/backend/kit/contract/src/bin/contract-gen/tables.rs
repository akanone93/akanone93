// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reads tables of the documents.

/// One row with its line number.
#[derive(Debug)]
pub(crate) struct Row {
    pub(crate) line: usize,
    pub(crate) cells: Vec<String>,
}

impl Row {
    /// One cell; empty if the row has fewer.
    pub(crate) fn cell(&self, place: usize) -> &str {
        self.cells.get(place).map_or("", String::as_str)
    }
}

/// The cells of a table line, or nothing if the line is no closed table line.
pub(crate) fn cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    let shielded = inner.replace("\\|", "\u{1}");
    let cells = shielded.split('|');
    Some(cells.map(|c| c.trim().replace('\u{1}', "|")).collect())
}

/// The rows of every table with exactly this header. A row with another number of cells is
/// refused with file and line.
pub(crate) fn rows(file: &str, text: &str, header: &[&str]) -> Result<Vec<Row>, String> {
    let mut found = Vec::new();
    let mut inside = false;
    for (line, content) in (1_usize..).zip(text.lines()) {
        let Some(cells) = cells(content) else {
            inside = false;
            continue;
        };
        if cells.iter().eq(header.iter()) {
            inside = true;
        } else if inside && !content.chars().all(|c| "|-: ".contains(c)) {
            if cells.len() != header.len() {
                return Err(format!("{file}:{line}: a row needs {} cells", header.len()));
            }
            found.push(Row { line, cells });
        }
    }
    Ok(found)
}

/// The texts between backticks, in their order.
pub(crate) fn terms(cell: &str) -> Vec<String> {
    let odd = cell.split('`').skip(1).step_by(2);
    odd.map(str::to_owned).collect()
}

/// Splits at commas that do not stand in parentheses.
pub(crate) fn parts(cell: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0_u32;
    for letter in cell.chars() {
        match letter {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if letter == ',' && depth == 0 {
            parts.push(String::new());
        } else if let Some(last) = parts.last_mut() {
            last.push(letter);
        }
    }
    parts.iter().map(|part| part.trim().to_owned()).collect()
}

/// Replaces each link by its text, since its path holds only in the source.
pub(crate) fn without_links(cell: &str) -> String {
    let mut out = String::new();
    let mut rest = cell;
    while let Some((before, after)) = rest.split_once("](") {
        let Some(((head, label), (_, tail))) = before.rsplit_once('[').zip(after.split_once(')'))
        else {
            break;
        };
        out.push_str(head);
        out.push_str(label);
        rest = tail;
    }
    out.push_str(rest);
    out
}
