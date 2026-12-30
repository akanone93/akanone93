// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The files of a statement: CSV with accounting columns, `camt.053` and MT940 (BUS-090), and
//! the base64 of a file part.

use crate::file_csv::harmless;
use kit_money::{Currency, Money};

use crate::Statement;

/// The day bounds of a statement.
pub(crate) struct Period<'a> {
    pub(crate) account: &'a str,
    pub(crate) from: &'a str,
    pub(crate) to: &'a str,
}

pub(crate) fn decimal(currency: Currency, units: i64) -> String {
    Money::new(currency, units).to_decimal_text()
}

/// A text cell that no spreadsheet reads as a formula, quoted.
pub(crate) fn cell(text: &str) -> String {
    let clean: String = text.replace(['\r', '\n'], " ");
    let clean = if clean.starts_with('\t') {
        format!("'{clean}")
    } else {
        harmless(&clean)
    };
    format!("\"{}\"", clean.replace('"', "\"\""))
}

pub(crate) fn csv(period: &Period<'_>, statement: &Statement) -> String {
    let currency = statement.currency;
    let code = currency.code();
    let mut balance = statement.opening;
    let mut rows = vec!["date,entry,reference,debit,credit,balance,currency,text".to_owned()];
    rows.push(format!(
        "{},,\"opening\",,,{},{code},",
        period.from,
        decimal(currency, balance)
    ));
    for entry in &statement.entries {
        balance = balance.saturating_add(entry.units);
        let amount = decimal(currency, entry.units.saturating_abs());
        let (debit, credit) = if entry.units < 0 {
            (amount.as_str(), "")
        } else {
            ("", amount.as_str())
        };
        rows.push(format!(
            "{},{},{},{debit},{credit},{},{code},{}",
            entry.date,
            cell(&entry.id),
            cell(&entry.reference),
            decimal(currency, balance),
            cell(&entry.text),
        ));
    }
    rows.push(String::new());
    rows.join("\r\n")
}

fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !c.is_control()) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn side(units: i64) -> &'static str {
    if units < 0 { "DBIT" } else { "CRDT" }
}

fn balance(currency: Currency, code: &str, units: i64, day: &str) -> String {
    format!(
        "<Bal><Tp><CdOrPrtry><Cd>{code}</Cd></CdOrPrtry></Tp><Amt Ccy=\"{}\">{}</Amt>\
         <CdtDbtInd>{}</CdtDbtInd><Dt><Dt>{day}</Dt></Dt></Bal>",
        currency.code(),
        decimal(currency, units.saturating_abs()),
        side(units)
    )
}

pub(crate) fn camt053(id: &str, period: &Period<'_>, statement: &Statement) -> String {
    let currency = statement.currency;
    let entries = statement
        .entries
        .iter()
        .map(|entry| {
            format!(
                "<Ntry><Amt Ccy=\"{}\">{}</Amt><CdtDbtInd>{}</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts>\
                 <BookgDt><Dt>{}</Dt></BookgDt><AcctSvcrRef>{}</AcctSvcrRef><NtryDtls><TxDtls>\
                 <Refs><EndToEndId>{}</EndToEndId></Refs><AddtlTxInf>{}</AddtlTxInf></TxDtls>\
                 </NtryDtls></Ntry>",
                currency.code(),
                decimal(currency, entry.units.saturating_abs()),
                side(entry.units),
                entry.date,
                xml(&entry.id),
                xml(&entry.reference),
                xml(&entry.text)
            )
        })
        .collect::<Vec<_>>()
        .concat();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt>\
         <GrpHdr><MsgId>{id}</MsgId><CreDtTm>{to}T00:00:00Z</CreDtTm></GrpHdr><Stmt><Id>{id}</Id>\
         <FrToDt><FrDtTm>{from}T00:00:00Z</FrDtTm><ToDtTm>{to}T23:59:59Z</ToDtTm></FrToDt>\
         <Acct><Id><Othr><Id>{account}</Id></Othr></Id></Acct>{opening}{closing}{entries}\
         </Stmt></BkToCstmrStmt></Document>",
        from = period.from,
        to = period.to,
        account = xml(period.account),
        opening = balance(currency, "OPBD", statement.opening, period.from),
        closing = balance(currency, "CLBD", statement.closing, period.to),
    )
}

/// The characters that the message format carries; every other one becomes a space.
fn swift(text: &str, longest: usize) -> String {
    text.chars()
        .take(longest)
        .map(|c| {
            if c.is_ascii_alphanumeric() || "/?().,'+ ".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect()
}

/// `YYMMDD` of a date written as `YYYY-MM-DD`.
fn short(day: &str) -> String {
    day.chars().filter(char::is_ascii_digit).skip(2).collect()
}

fn amount940(currency: Currency, units: i64) -> String {
    let text = decimal(currency, units.saturating_abs()).replace('.', ",");
    if text.contains(',') {
        text
    } else {
        format!("{text},")
    }
}

fn mark(units: i64) -> char {
    if units < 0 { 'D' } else { 'C' }
}

pub(crate) fn mt940(id: &str, period: &Period<'_>, statement: &Statement) -> String {
    let currency = statement.currency;
    let line = |tag: &str, units: i64, day: &str| {
        format!(
            ":{tag}:{}{}{}{}",
            mark(units),
            short(day),
            currency.code(),
            amount940(currency, units)
        )
    };
    let reference: String = id.chars().filter(|c| *c != '-').take(16).collect();
    let mut rows = vec![
        format!(":20:{reference}"),
        format!(":25:{}", swift(&period.account.replace('_', "/"), 35)),
        ":28C:1/1".to_owned(),
        line("60F", statement.opening, period.from),
    ];
    for entry in &statement.entries {
        rows.push(format!(
            ":61:{}{}{}NTRF{}",
            short(&entry.date.to_string()),
            mark(entry.units),
            amount940(currency, entry.units),
            swift(&entry.reference, 16)
        ));
        rows.push(format!(":86:{}", swift(&entry.text, 65)));
    }
    rows.push(line("62F", statement.closing, period.to));
    rows.push("-".to_owned());
    rows.join("\r\n")
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut group = 0_u32;
        for place in 0..3 {
            group = (group << 8) | u32::from(chunk.get(place).copied().unwrap_or(0));
        }
        for (digit, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let value = usize::try_from((group >> shift) & 63).unwrap_or_default();
            let used = digit <= chunk.len();
            let sign = DIGITS.get(value).filter(|_| used).copied().unwrap_or(b'=');
            out.push(char::from(sign));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use kit_ids::CalendarDate;
    use kit_money::Currency;

    use super::{Period, base64, camt053, csv, mt940};
    use crate::{Entry, Statement};

    fn sample() -> Statement {
        let entry = |units, text: &str| Entry {
            id: "e1".to_owned(),
            date: CalendarDate::parse("2026-01-02").unwrap(),
            units,
            reference: "=1+1".to_owned(),
            text: text.to_owned(),
        };
        Statement {
            currency: Currency::parse("ETB").unwrap(),
            opening: 1000,
            closing: 1200,
            entries: vec![entry(500, "@cmd <a&b>"), entry(-300, "-2+3")],
        }
    }

    const PERIOD: Period<'_> = Period {
        account: "wal_1",
        from: "2026-01-01",
        to: "2026-01-31",
    };

    // Verifies: BUS-090.
    #[test]
    fn no_cell_begins_a_formula_and_every_format_carries_both_balances() {
        let table = csv(&PERIOD, &sample());
        assert!(table.contains("\"'=1+1\""));
        assert!(table.contains("\"'@cmd <a&b>\""));
        assert!(table.contains("\"'-2+3\""));
        assert!(table.contains(",3.00,,12.00,ETB"));
        let camt = camt053("x", &PERIOD, &sample());
        assert!(camt.contains("@cmd &lt;a&amp;b&gt;") && camt.contains(">OPBD<"));
        let swift = mt940("x", &PERIOD, &sample());
        assert!(swift.contains(":60F:C260101ETB10,00") && swift.contains(":62F:C260131ETB12,00"));
        assert!(swift.contains(":61:260102D3,00NTRF"));
    }

    // Verifies: BUS-090.
    #[test]
    fn base64_is_padded() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
