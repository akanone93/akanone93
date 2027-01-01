// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector `iso20022-file`: files of a bank as lines. `camt.053` and MT940 give an
//! `account_statement`, `pain.002` gives a `payment_status`. It is made of pure functions that
//! run in a process of their own (`CNX-057`).

use std::collections::BTreeSet;

use kit_connector::{FileHeader, FileLine};
use kit_formats::{FormatFault, Side, State, Statement, camt053, mt940, statuses};

/// The form of a statement that the bank sends; the document of the institution names it, and
/// nothing is guessed from the bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `camt.053`.
    Camt053,
    /// MT940.
    Mt940,
}

/// One statement as the contract describes it (§8.2). It has no `Debug`, because it names accounts.
#[derive(Clone)]
pub struct AccountStatement {
    /// The common header.
    pub header: FileHeader,
    /// The balance before in minor units, below zero for a debit.
    pub opening: i64,
    /// The balance after.
    pub closing: i64,
    /// The lines.
    pub lines: Vec<FileLine>,
    /// What the format lacks and was worked out here, so that a check of it proves nothing.
    pub calculated: Vec<&'static str>,
}

/// One line of a `payment_status`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaymentStatus {
    /// The reference that we gave.
    pub reference: String,
    /// Whether it is settled; otherwise it was refused.
    pub settled: bool,
    /// The reference of the bank.
    pub external_ref: Option<String>,
    /// The code of the refusal.
    pub external_code: Option<String>,
}

fn one(statement: Statement) -> Option<AccountStatement> {
    // Without a number nobody notices that a statement is missing.
    let number = statement.number.filter(|number| *number > 0)?;
    let mut calculated = vec![
        "previous_number",
        "line_count",
        "total_debit",
        "total_credit",
    ];
    let (mut debit, mut credit) = (0_u64, 0_u64);
    let mut seen = BTreeSet::new();
    let mut lines = Vec::with_capacity(statement.entries.len());
    for (place, entry) in (1_u32..).zip(statement.entries) {
        let amount = u64::try_from(entry.amount.minor_units()).ok()?;
        let is_debit = entry.side == Side::Debit;
        let sum = if is_debit { &mut debit } else { &mut credit };
        *sum = sum.checked_add(amount)?;
        let external_ref = if let Some(given) = entry.external {
            given
        } else {
            // The same file gives the same names again, so that no line counts twice.
            if calculated.last() != Some(&"external_ref") {
                calculated.push("external_ref");
            }
            format!("{}/{number}/{place}", statement.id)
        };
        // Two lines of one name would be one line for the wallet.
        seen.insert(external_ref.clone()).then_some(())?;
        // A line for several payments belongs to none of them alone.
        let mut references = entry.references.into_iter();
        let request_key = references.next().filter(|_| references.next().is_none());
        lines.push(FileLine {
            external_ref,
            request_key,
            amount,
            currency: entry.amount.currency().code().to_owned(),
            debit: is_debit,
            to: String::new(),
        });
    }
    Some(AccountStatement {
        header: FileHeader {
            file_number: number,
            previous_number: number.checked_sub(1)?,
            account: statement.account,
            currency: statement.opening.currency().code().to_owned(),
            line_count: u64::try_from(lines.len()).ok()?,
            total_debit: debit,
            total_credit: credit,
        },
        opening: statement.opening.minor_units(),
        closing: statement.closing.minor_units(),
        lines,
        calculated,
    })
}

/// The statements of a file.
///
/// # Errors
/// Unreadable, too long, contradicting itself, without a number, or with two lines of one name.
pub fn account_statements(bytes: &[u8], form: Form) -> Result<Vec<AccountStatement>, FormatFault> {
    let all = match form {
        Form::Camt053 => camt053(bytes),
        Form::Mt940 => mt940(bytes),
    }?;
    let all = all.into_iter().map(one).collect::<Option<_>>();
    all.ok_or(FormatFault::Contradiction)
}

/// The payments of a `pain.002` whose end is certain. One that waits, or whose code nobody
/// knows, is no line: it stays open until another file or the statement decides it (`CNX-017`).
///
/// # Errors
/// Unreadable, too long or contradicting itself.
pub fn payment_statuses(bytes: &[u8]) -> Result<Vec<PaymentStatus>, FormatFault> {
    let (found, _) = statuses(bytes)?;
    let certain = found.into_iter().filter_map(|one| {
        let settled = match one.state {
            State::Settled => true,
            State::Refused => false,
            State::Accepted | State::Unknown => return None,
        };
        Some(PaymentStatus {
            reference: one.reference,
            settled,
            external_ref: one.external,
            external_code: one.reason.filter(|_| !settled),
        })
    });
    Ok(certain.collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use kit_connector::check_file;

    use super::*;

    const FILE: &str = ":20:S1\n:25:XT001\n:28C:7/1\n:60F:C270301EUR100,00\n\
        :61:270301C12,50NTRFK1//B1\n:61:270301D2,50NMSCNONREF\n:62F:C270301EUR110,00\n-";

    // Verifies: CNX-051.
    #[test]
    fn a_statement_gives_lines_that_pass_the_checks_of_the_kit() {
        let read = account_statements(FILE.as_bytes(), Form::Mt940).unwrap();
        let read = read.first().unwrap();
        let faults = check_file(&read.header, &read.lines, ("XT001", "EUR"), 6);
        assert_eq!(faults.len(), 0);
        // The number after the next one is missing: later files wait.
        let faults = check_file(&read.header, &read.lines, ("XT001", "EUR"), 5);
        assert_eq!(faults.len(), 1);
        let [first, second] = read.lines.as_slice() else {
            unreachable!("two lines")
        };
        assert_eq!(first.request_key.as_deref(), Some("K1"));
        assert_eq!(
            (second.external_ref.as_str(), second.debit),
            ("S1/7/2", true)
        );
        assert!(read.calculated.contains(&"external_ref"));
        assert_eq!((read.opening, read.closing), (10_000, 11_000));
    }

    #[test]
    fn two_lines_of_one_name_or_no_number_are_refused() {
        let twice = FILE.replace("NMSCNONREF", "NMSCNONREF//B1");
        let none = FILE.replace(":28C:7/1", ":28C:0/1");
        for wrong in [twice, none] {
            let read = account_statements(wrong.as_bytes(), Form::Mt940);
            assert_eq!(read.err(), Some(FormatFault::Contradiction));
        }
        // The form is that of the document, never a guess.
        assert!(account_statements(FILE.as_bytes(), Form::Camt053).is_err());
    }

    // Verifies: CNX-017.
    #[test]
    fn only_a_certain_end_is_a_line_of_the_status() {
        let of = |key: &str, state: &str| {
            format!(
                "<TxInfAndSts><OrgnlEndToEndId>{key}</OrgnlEndToEndId><TxSts>{state}</TxSts>\
                 <StsRsnInf><Rsn><Cd>AC04</Cd></Rsn></StsRsnInf></TxInfAndSts>"
            )
        };
        let all = [
            of("K1", "ACSC"),
            of("K2", "ACSP"),
            of("K3", "RJCT"),
            of("K4", "ODD"),
        ];
        let text = format!(
            "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.002.001.10\"><CstmrPmtStsRpt>\
             <OrgnlPmtInfAndSts>{}</OrgnlPmtInfAndSts></CstmrPmtStsRpt></Document>",
            all.concat()
        );
        let read = payment_statuses(text.as_bytes()).unwrap();
        let short: Vec<_> = read
            .iter()
            .map(|one| {
                (
                    one.reference.as_str(),
                    one.settled,
                    one.external_code.as_deref(),
                )
            })
            .collect();
        assert_eq!(short, [("K1", true, None), ("K3", false, Some("AC04"))]);
    }
}
