// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The content of a statement: its lines, its sums and the file with values separated by
//! commas. The sums are exact, or there is no statement (ACC-051).

use kit_contract::Code;
use kit_ids::Instant;
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::history::direction_of;
use crate::store::Row;
use crate::{AccountDirection, AccountModule};

/// One booked entry with what it did to the balance.
pub(crate) struct Line {
    at: Instant,
    reference: String,
    r#type: Code,
    way: AccountDirection,
    amount: Money,
    fee: Money,
    tax: Money,
    name: String,
    balance: Money,
}

/// The lines so far and the balance after them.
pub(crate) struct Sheets {
    pub(crate) lines: Vec<Line>,
    opening: Money,
    balance: Money,
}

const HEAD: &str =
    "booked_at,reference,type,direction,amount,fee,tax,currency,counterparty,balance";

/// A cell of text. A table program would read a cell that begins with one of these signs as a
/// formula, so a quote stands before it (ACC-053).
pub(crate) fn cell(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let first = clean.trim_start().chars().next();
    let formula = first.is_some_and(|c| "=+-@|%\u{ff1d}\u{ff0b}\u{ff0d}\u{ff20}".contains(c));
    let mark = if formula { "'" } else { "" };
    format!("\"{mark}{}\"", clean.replace('"', "\"\""))
}

impl Sheets {
    pub(crate) const fn from(opening: Money) -> Self {
        Self {
            lines: Vec::new(),
            opening,
            balance: opening,
        }
    }

    /// Adds an entry. Its charges were taken from the same account, whichever way it went.
    pub(crate) fn add(
        &mut self,
        module: &AccountModule,
        row: &Row,
        place: &str,
    ) -> Result<(), Fault> {
        let currency = self.balance.currency();
        let money = |name| row.number(name).map(|minor| Money::new(currency, minor));
        let zero = Money::new(currency, 0);
        let (amount, fee, tax) = (
            money("amount").ok_or(Fault::Damaged("amount"))?,
            money("fee").unwrap_or(zero),
            money("tax").unwrap_or(zero),
        );
        let way = direction_of(row.text("direction")?)?;
        let sums = |balance: Money| {
            let moved = match way {
                AccountDirection::In => balance.checked_add(amount)?,
                AccountDirection::Out => balance.checked_sub(amount)?,
            };
            moved.checked_sub(fee)?.checked_sub(tax)
        };
        self.balance = sums(self.balance).map_err(|_| Fault::Damaged("sum"))?;
        let reference = row.opt("movement").or(row.opt("network_ref"));
        self.lines.push(Line {
            at: row.instant("at").ok_or(Fault::Damaged("at"))?,
            reference: reference.unwrap_or_default().to_owned(),
            r#type: row.code("type").ok_or(Fault::Damaged("type"))?,
            way,
            amount,
            fee,
            tax,
            name: row.opened(module, "name", place)?.unwrap_or_default(),
            balance: self.balance,
        });
        Ok(())
    }

    /// The opening balance and all entries give this closing balance.
    pub(crate) fn agree(&self, closing: Money) -> bool {
        self.balance == closing
    }

    /// The statement as values separated by commas.
    pub(crate) fn csv(&self) -> String {
        let mut text = format!("{HEAD}\r\n");
        for line in &self.lines {
            let cells = [
                cell(&line.at.to_string()),
                cell(&line.reference),
                cell(line.r#type.as_str()),
                cell(line.way.code()),
                line.amount.to_decimal_text(),
                line.fee.to_decimal_text(),
                line.tax.to_decimal_text(),
                cell(line.amount.currency().code()),
                cell(&line.name),
                line.balance.to_decimal_text(),
            ];
            text.push_str(&cells.join(","));
            text.push_str("\r\n");
        }
        text
    }

    /// The statement for the page.
    pub(crate) fn page(&self) -> Value {
        let lines = self.lines.iter().map(|line| {
            json!({"booked_at": line.at.to_string(), "reference": line.reference,
                "type": line.r#type.as_str(), "direction": line.way.code(),
                "amount": line.amount.to_decimal_text(), "fee": line.fee.to_decimal_text(),
                "tax": line.tax.to_decimal_text(), "name": line.name,
                "balance": line.balance.to_decimal_text()})
        });
        json!({"opening": self.opening.to_decimal_text(),
            "closing": self.balance.to_decimal_text(),
            "currency": self.balance.currency().code(), "lines": lines.collect::<Vec<_>>()})
    }
}

/// An amount of money in this currency only.
pub(crate) fn only(currency: Currency, money: Money) -> Result<Money, Fault> {
    (money.currency() == currency)
        .then_some(money)
        .ok_or(Fault::Damaged("currency"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use kit_money::{Currency, Money};

    use super::cell;

    // Verifies: ACC-053 (P).
    #[test]
    fn no_cell_begins_a_formula() {
        for sign in ["=", "+", "-", "@", "|", "%", "\u{ff1d}"] {
            for before in ["", " ", "\t", "\r\n", "\u{a0}"] {
                let text = cell(&format!("{before}{sign}1+1"));
                assert!(text.starts_with("\"'"), "{text}");
            }
        }
        assert_eq!(cell("A \"B\", C"), "\"A \"\"B\"\", C\"");
        assert_eq!(cell("A\r\nB"), "\"A  B\"");
    }

    // Verifies: ACC-010 (U).
    #[test]
    fn an_amount_has_the_decimals_of_its_currency() {
        for (code, text) in [("XAF", "12345"), ("USD", "123.45"), ("KWD", "12.345")] {
            let currency = Currency::parse(code).unwrap();
            assert_eq!(Money::new(currency, 12_345).to_decimal_text(), text);
        }
    }
}
