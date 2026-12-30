// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The template of a file of debits: the five values of a payment line, then the reference
//! and the signing day of the mandate. What the reader does not know it refuses.

use kit_ids::CalendarDate;
use serde_json::{Value, json};

use crate::file_csv::{Fields, LONGEST_LINE, Sheet, cells, sheet};

const HEADER: &str = "account,name,amount,currency,reference,mandate,signed";

/// What a line names beside the payment. The reference is the one of the line of the
/// collection.
pub(crate) struct Named {
    row: u32,
    reference: String,
    mandate: String,
    signed: String,
}

pub(crate) fn mandate_reference(text: &str) -> bool {
    (1..=35).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn line(row: u32, text: &str) -> Option<(Fields, Named)> {
    let found = cells(text, ',').filter(|_| text.len() <= LONGEST_LINE)?;
    let [account, name, amount, currency, reference, mandate, signed] =
        <[String; 7]>::try_from(found).ok()?;
    CalendarDate::parse(&signed).ok()?;
    if !mandate_reference(&mandate) {
        return None;
    }
    let named = Named {
        row,
        reference: reference.clone(),
        mandate,
        signed,
    };
    Some(([account, name, amount, currency, reference], named))
}

/// The payments of the file and what each names of its mandate.
pub(crate) fn read(bytes: &[u8]) -> Result<(Sheet, Vec<Named>), Vec<u32>> {
    let text = core::str::from_utf8(bytes).map_err(|_| vec![1_u32])?;
    let mut all = text
        .split_terminator('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line));
    if all.next() != Some(HEADER) {
        return Err(vec![1]);
    }
    let mut names = Vec::new();
    let found = (2_u32..).zip(all).map(|(row, text)| {
        let fields = line(row, text).map(|(fields, named)| {
            names.push(named);
            fields
        });
        (row, fields)
    });
    let sheet = sheet(found)?;
    Ok((sheet, names))
}

/// Adds to each line, by its row, what the database matches it with.
pub(crate) fn name(lines: &mut [Value], named: &[Named]) {
    // Both come from the file in the order of its rows.
    let mut rest = named.iter().peekable();
    for line in lines {
        let row = line.get("row_no").and_then(Value::as_u64);
        while rest.next_if(|n| Some(u64::from(n.row)) < row).is_some() {}
        let Some(found) = rest.next_if(|n| Some(u64::from(n.row)) == row) else {
            continue;
        };
        if let Some(line) = line.as_object_mut() {
            line.insert("reference".to_owned(), json!(found.reference));
            line.insert("mandate".to_owned(), json!(found.mandate));
            line.insert("signed".to_owned(), json!(found.signed));
        }
    }
}
