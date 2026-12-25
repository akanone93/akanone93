// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! G. Files.

use kit_connector::{FileHeader, FileLine, Sent};

use crate::cases::d::SETTLEMENT;
use crate::cases::{Done, PASS, Run, ensure};
use crate::external::lock;
use crate::rig::{CURRENCY, Rig};
use crate::subject::Expect;

const NONE: Run = Ok(Done::NotApplicable("files"));

fn expect() -> Expect {
    Expect {
        account: SETTLEMENT.to_owned(),
        currency: CURRENCY.to_owned(),
        previous: 0,
    }
}

fn incoming(rig: &Rig<'_>) -> Option<&'static str> {
    rig.manifest.files.iter().find(|f| !f.1).map(|f| f.0)
}

/// Makes payments and gives the statement of the external system.
fn statement(rig: &mut Rig<'_>) -> Result<(Vec<u8>, u64), &'static str> {
    let mut sum = 0_u64;
    let operation = rig.any()?;
    for _ in 0..3 {
        let request = rig.request(operation);
        let key = rig.key();
        rig.send(&request, &key)?;
        sum = sum.saturating_add(request.money.map_or(0, |m| m.0));
    }
    Ok((lock(&rig.system).statement(1, CURRENCY), sum))
}

pub(crate) fn g1(rig: &mut Rig<'_>) -> Run {
    if rig.manifest.files.is_empty() {
        return NONE;
    }
    if let Some(kind) = incoming(rig) {
        let (bytes, sum) = statement(rig)?;
        let read = || rig.subject.read_file(kind, &bytes, &expect());
        let (header, lines) = read().map_err(|_| "right_file_refused")?;
        let right = lines.len() == 3 && header.line_count == 3 && header.total_debit == sum;
        ensure(right, "sums_differ")?;
        let (again, same) = read().map_err(|_| "right_file_refused")?;
        ensure(again == header && same == lines, "read_differs")?;
    }
    let files = rig.manifest.files;
    for (kind, _) in files.iter().filter(|f| f.1) {
        let (header, lines) = outgoing(&[("k-1".to_owned(), 5_000, "phone:+251000000002")]);
        let bytes = rig.subject.write_file(kind, &header, &lines);
        let read = rig.subject.read_file(kind, &bytes, &expect());
        let (again, same) = read.map_err(|_| "own_file_refused")?;
        ensure(again == header && same == lines, "read_differs")?;
    }
    PASS
}

/// The file with one thing changed.
fn changed(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    text.replacen(from, to, 1).into_bytes()
}

pub(crate) fn g2(rig: &mut Rig<'_>) -> Run {
    let Some(kind) = incoming(rig) else {
        return NONE;
    };
    let (bytes, sum) = statement(rig)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let last = text.lines().last().ok_or("empty_file")?;
    let cut = bytes
        .get(..bytes.len().saturating_sub(last.len() / 2))
        .ok_or("empty_file")?;
    let mut twice = changed(&bytes, "\"lineCount\":3", "\"lineCount\":4");
    twice.extend_from_slice(last.as_bytes());
    let wrong_sum = format!("\"totalDebit\":{}", sum.saturating_add(1));
    let cases = [
        (cut.to_vec(), expect(), "unreadable"),
        (
            changed(&bytes, &format!("\"totalDebit\":{sum}"), &wrong_sum),
            expect(),
            "sum",
        ),
        (
            changed(&bytes, "\"lineCount\":3", "\"lineCount\":2"),
            expect(),
            "count",
        ),
        (
            bytes.clone(),
            Expect {
                account: "OTHER".to_owned(),
                ..expect()
            },
            "account",
        ),
        (
            bytes.clone(),
            Expect {
                currency: "ETB".to_owned(),
                ..expect()
            },
            "currency",
        ),
        (twice, expect(), "twice"),
        (
            bytes.clone(),
            Expect {
                previous: 4,
                ..expect()
            },
            "number",
        ),
    ];
    for (file, expected, code) in cases {
        let read = rig.subject.read_file(kind, &file, &expected);
        let faults = read.err().ok_or("faulty_file_taken")?;
        ensure(faults.iter().any(|f| f.code == code), "other_code")?;
    }
    PASS
}

/// A payment file of these requests.
fn outgoing(payments: &[(String, u64, &str)]) -> (FileHeader, Vec<FileLine>) {
    let lines: Vec<FileLine> = payments
        .iter()
        .map(|(key, amount, to)| FileLine {
            external_ref: key.clone(),
            request_key: Some(key.clone()),
            amount: *amount,
            currency: CURRENCY.to_owned(),
            debit: true,
            to: (*to).to_owned(),
        })
        .collect();
    let header = FileHeader {
        file_number: 1,
        previous_number: 0,
        account: SETTLEMENT.to_owned(),
        currency: CURRENCY.to_owned(),
        line_count: u64::try_from(lines.len()).unwrap_or(u64::MAX),
        total_debit: lines.iter().fold(0, |s, l| s.saturating_add(l.amount)),
        total_credit: 0,
    };
    (header, lines)
}

/// Three payments with their instructions and permits.
type Batch = (Vec<(String, u64, &'static str)>, Vec<(String, String)>);

fn batch(rig: &mut Rig<'_>) -> Result<Batch, &'static str> {
    let operation = rig.paying().ok_or("no_money")?;
    let (mut payments, mut statements) = (Vec::new(), Vec::new());
    for _ in 0..3 {
        let mut request = rig.request(operation);
        "phone:+251000000002".clone_into(&mut request.account);
        let key = rig.key();
        statements.push(rig.statements(&request, &key)?.ok_or("no_money")?);
        let amount = request.money.ok_or("no_money")?.0;
        payments.push((key, amount, "phone:+251000000002"));
    }
    Ok((payments, statements))
}

fn out_kind(rig: &Rig<'_>) -> Option<&'static str> {
    let kind = rig.manifest.files.iter().find(|f| f.1).map(|f| f.0);
    kind.filter(|_| rig.paying().is_some())
}

pub(crate) fn g3(rig: &mut Rig<'_>) -> Run {
    let Some(kind) = out_kind(rig) else {
        return NONE;
    };
    let (payments, statements) = batch(rig)?;
    for line in 0..payments.len() {
        let mut other = payments.clone();
        let amount = &mut other.get_mut(line).ok_or("no_line")?.1;
        *amount = amount.saturating_add(1);
        let (header, lines) = outgoing(&other);
        let bytes = rig.subject.write_file(kind, &header, &lines);
        let sent = rig
            .gate
            .put_file("payments-1", &bytes, &statements, rig.now);
        ensure(matches!(sent, Sent::NotWritten(_)), "altered_file_sent")?;
    }
    ensure(rig.arrived() == 0, "something_arrived")?;
    let (header, lines) = outgoing(&payments);
    let bytes = rig.subject.write_file(kind, &header, &lines);
    let sent = rig
        .gate
        .put_file("payments-1", &bytes, &statements, rig.now);
    ensure(matches!(sent, Sent::Answered { .. }), "right_file_refused")?;
    PASS
}

pub(crate) fn g4(rig: &mut Rig<'_>) -> Run {
    let Some(kind) = out_kind(rig) else {
        return NONE;
    };
    let (payments, statements) = batch(rig)?;
    let (header, lines) = outgoing(&payments);
    let bytes = rig.subject.write_file(kind, &header, &lines);
    let again = rig.subject.write_file(kind, &header, &lines);
    ensure(bytes == again, "other_bytes")?;
    // The answer is lost and the file is put again.
    for _ in 0..2 {
        rig.gate
            .put_file("payments-1", &bytes, &statements, rig.now);
    }
    let files = lock(&rig.system).delivered_files();
    ensure(files == 1, "not_one_file")?;
    PASS
}
