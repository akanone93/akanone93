// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The files of the sample connector: one object in each line, the first one the header.

use kit_connector::{ANSWER_BYTES, FileError, FileHeader, FileLine, check_file, strict};
use serde_json::{Map, Value, json};

use crate::subject::Expect;

/// The longest file that is read (`connector.fileMaxSize`).
const FILE_BYTES: usize = 200 << 20;
/// The kind that goes out.
const PAYMENTS: &str = "payment_file";

fn header(fields: &Map<String, Value>) -> Option<FileHeader> {
    let number = |name: &str| fields.get(name).and_then(Value::as_u64);
    let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
    Some(FileHeader {
        file_number: number("fileNumber")?,
        previous_number: number("previousNumber")?,
        account: text("account")?,
        currency: text("currency")?,
        line_count: number("lineCount")?,
        total_debit: number("totalDebit")?,
        total_credit: number("totalCredit")?,
    })
}

fn line(kind: &str, fields: &Map<String, Value>) -> Option<FileLine> {
    let text = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
    if kind == PAYMENTS {
        let key = text("ref")?;
        return Some(FileLine {
            external_ref: key.clone(),
            request_key: Some(key),
            amount: text("amt")?.parse().ok()?,
            currency: text("ccy")?,
            debit: true,
            to: text("to")?,
        });
    }
    Some(FileLine {
        external_ref: text("externalRef")?,
        request_key: text("requestKey"),
        amount: fields.get("amount").and_then(Value::as_u64)?,
        currency: text("currency")?,
        debit: fields.get("debit").and_then(Value::as_bool)?,
        to: String::new(),
    })
}

/// Header and lines; a line that cannot be read refuses the file.
pub(super) fn parse(kind: &str, bytes: &[u8]) -> Result<(FileHeader, Vec<FileLine>), FileError> {
    let unreadable = |line| FileError {
        line,
        code: "unreadable",
    };
    if bytes.len() > FILE_BYTES {
        return Err(unreadable(0));
    }
    let mut rows = bytes.split(|b| *b == b'\n').filter(|r| !r.is_empty());
    let first = rows.next().and_then(|r| strict(r, ANSWER_BYTES));
    let head = first.as_ref().and_then(header).ok_or(unreadable(0))?;
    let lines = (1..)
        .zip(rows)
        .map(|(number, row)| {
            let fields = strict(row, ANSWER_BYTES);
            let found = fields.as_ref().and_then(|f| line(kind, f));
            found.ok_or(unreadable(number))
        })
        .collect::<Result<_, _>>()?;
    Ok((head, lines))
}

/// Checks a read file against what it has to be about.
pub(super) fn checked(
    (header, lines): (FileHeader, Vec<FileLine>),
    expect: &Expect,
) -> Result<(FileHeader, Vec<FileLine>), Vec<FileError>> {
    let about = (&*expect.account, &*expect.currency);
    let faults = check_file(&header, &lines, about, expect.previous);
    if faults.is_empty() {
        Ok((header, lines))
    } else {
        Err(faults)
    }
}

/// The same lines give the same bytes.
pub(super) fn written(kind: &str, header: &FileHeader, lines: &[FileLine]) -> Vec<u8> {
    let mut out = json!({"fileNumber": header.file_number,
        "previousNumber": header.previous_number, "account": header.account,
        "currency": header.currency, "lineCount": header.line_count,
        "totalDebit": header.total_debit, "totalCredit": header.total_credit})
    .to_string();
    for line in lines {
        let row = if kind == PAYMENTS {
            json!({"ref": line.external_ref, "amt": line.amount.to_string(),
                "ccy": line.currency, "to": line.to})
        } else {
            json!({"externalRef": line.external_ref, "requestKey": line.request_key,
                "amount": line.amount, "currency": line.currency, "debit": line.debit})
        };
        out.push('\n');
        out.push_str(&row.to_string());
    }
    out.push('\n');
    out.into_bytes()
}
