// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Checks of a file (§8.2) that no connector writes itself: numbers, count, sums, account,
//! currency and repeats. A file with one fault is refused as a whole.

use std::collections::BTreeSet;

/// What every file says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHeader {
    /// Its number.
    pub file_number: u64,
    /// The number of the file before it.
    pub previous_number: u64,
    /// The account it is about.
    pub account: String,
    /// Currency of every line.
    pub currency: String,
    /// How many lines follow.
    pub line_count: u64,
    /// Sum of the debit lines.
    pub total_debit: u64,
    /// Sum of the credit lines.
    pub total_credit: u64,
}

/// One line. It has no `Debug`: it names an account.
#[derive(Clone, PartialEq, Eq)]
pub struct FileLine {
    /// Reference of the external system.
    pub external_ref: String,
    /// The request it belongs to.
    pub request_key: Option<String>,
    /// Amount in minor units.
    pub amount: u64,
    /// Currency.
    pub currency: String,
    /// Whether money left the account.
    pub debit: bool,
    /// Destination of a line that goes out, empty in a statement.
    pub to: String,
}

/// A fault with its line, 0 for the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileError {
    /// The line.
    pub line: usize,
    /// `number`, `count`, `sum`, `account`, `currency`, `twice` or `unreadable`.
    pub code: &'static str,
}

fn fault(line: usize, code: &'static str) -> FileError {
    FileError { line, code }
}

/// Every fault of a file that should be about `account` and follow `previous`.
#[must_use]
pub fn check_file(
    header: &FileHeader,
    lines: &[FileLine],
    (account, currency): (&str, &str),
    previous: u64,
) -> Vec<FileError> {
    let mut faults = Vec::new();
    if header.previous_number != previous || Some(header.file_number) != previous.checked_add(1) {
        faults.push(fault(0, "number"));
    }
    if header.account != account {
        faults.push(fault(0, "account"));
    }
    if header.currency != currency {
        faults.push(fault(0, "currency"));
    }
    if u64::try_from(lines.len()).ok() != Some(header.line_count) {
        faults.push(fault(0, "count"));
    }
    let mut seen = BTreeSet::new();
    let (mut debit, mut credit) = (Some(0_u64), Some(0_u64));
    for (number, line) in (1..).zip(lines) {
        if line.currency != header.currency {
            faults.push(fault(number, "currency"));
        }
        if !seen.insert(&line.external_ref) {
            faults.push(fault(number, "twice"));
        }
        let sum = if line.debit { &mut debit } else { &mut credit };
        *sum = sum.and_then(|s| s.checked_add(line.amount));
    }
    if debit != Some(header.total_debit) || credit != Some(header.total_credit) {
        faults.push(fault(0, "sum"));
    }
    faults
}

/// A name of a file as it may be taken: it is compared with a pattern and never used as a path.
#[must_use]
pub fn safe_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
    !name.is_empty() && name.len() <= 255 && !name.starts_with('.') && name.bytes().all(plain)
}
