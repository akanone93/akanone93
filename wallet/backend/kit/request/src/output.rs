// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every value is encoded for the place where it is written (`SCR-053`).

use core::fmt::Write as _;

/// Control characters other than the line break and the tab have no place in any text.
fn printable(text: &str) -> impl Iterator<Item = char> {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
}

/// For the content of an element or a quoted attribute of a page.
#[must_use]
pub fn html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in printable(text) {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// For XML, where the same characters have a meaning.
#[must_use]
pub fn xml(text: &str) -> String {
    html(text)
}

/// One cell of a CSV file, always quoted. A cell that a spreadsheet would take for a formula
/// begins with an apostrophe.
#[must_use]
pub fn csv_cell(text: &str) -> String {
    let formula = ['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'];
    // Some programs drop leading spaces before they look for a formula.
    let first = text.starts_with(formula) || text.trim_start().starts_with(formula);
    let guard = if first { "'" } else { "" };
    let kept: String = printable(text).collect();
    format!("\"{guard}{}\"", kept.replace('"', "\"\""))
}

/// For a line of a log: no line break and no control character survives as itself.
#[must_use]
pub fn log_line(text: &str) -> String {
    text.chars().flat_map(char::escape_default).collect()
}

/// One part of a web address: everything but letters, digits and `-._~` is written as `%XX`.
#[must_use]
pub fn url_part(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else if write!(out, "%{byte:02X}").is_err() {
            break;
        }
    }
    out
}

/// For a message to a phone: no control character and no character that turns the direction of
/// the text.
#[must_use]
pub fn message(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    printable(text).filter(|c| !turns(*c)).collect()
}
