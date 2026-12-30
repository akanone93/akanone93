// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What statements and invoices of a company look like (BUS-072, BUS-090).

use kit_document::{Field, Form, Look, Part, Shape};
use serde_json::{Value, json};

use crate::Statement;
use crate::formats::{Period, decimal};

/// The statement of an account.
pub const STATEMENT: Form = Form {
    name: "business_statement",
    look: Look::Sheet,
    parts: &[
        Part::Fields(&[
            Field::new("account", Shape::Text),
            Field::new("from", Shape::Day),
            Field::new("to", Shape::Day),
            Field::new("opening", Shape::Amount),
            Field::new("closing", Shape::Amount),
        ]),
        Part::Table(
            "lines",
            &[
                Field::new("date", Shape::Day).share(3),
                Field::new("text", Shape::Text).share(6).maybe(),
                Field::new("reference", Shape::Text).share(4),
                Field::new("amount", Shape::Amount).share(3),
                Field::new("balance", Shape::Amount).share(3),
            ],
        ),
    ],
    unprinted: &["lines.id"],
};

/// An invoice. The program puts the name of the customer and the text of each line, which are
/// kept as references, in their place before it fills the form.
pub const INVOICE: Form = Form {
    name: "invoice",
    look: Look::Sheet,
    parts: &[
        Part::Fields(&[
            Field::new("number", Shape::Count),
            Field::new("series", Shape::Text).maybe(),
            Field::new("customer", Shape::Text).at("customerRef"),
            Field::new("due", Shape::Day).at("dueDate"),
            Field::new("reference", Shape::Text),
        ]),
        Part::Table(
            "lines",
            &[
                Field::new("text", Shape::Text)
                    .at("descriptionRef")
                    .share(6),
                Field::new("quantity", Shape::Thousandths).at("quantityMilli"),
                Field::new("price", Shape::Money).at("unitPrice").share(3),
                Field::new("rate", Shape::Percent).at("tax"),
            ],
        ),
        Part::Fields(&[
            Field::new("net", Shape::Money),
            Field::new("tax", Shape::Money),
            Field::new("gross", Shape::Money),
            Field::new("open", Shape::Money),
            Field::new("authority_number", Shape::Text)
                .at("authority.number")
                .maybe(),
            Field::new("authority_signature", Shape::Text)
                .at("authority.signature")
                .maybe(),
            Field::new("authority_code", Shape::Text)
                .at("authority.code")
                .maybe(),
        ]),
        Part::Code,
    ],
    unprinted: &[
        "invoiceId",
        "paid",
        "state",
        "remindersSent",
        "reminderPlan",
    ],
};

/// Everything that stands on the statement; nothing if a balance cannot be written.
pub(crate) fn statement(period: &Period<'_>, statement: &Statement) -> Option<Value> {
    let mut balance = statement.opening;
    let lines = statement.entries.iter().map(|entry| {
        balance = balance.checked_add(entry.units)?;
        let text = entry.text.replace(char::is_control, " ");
        Some(
            json!({"id": entry.id, "date": entry.date.to_string(), "text": text,
            "reference": entry.reference, "amount": decimal(statement.currency, entry.units),
            "balance": decimal(statement.currency, balance)}),
        )
    });
    let lines: Option<Vec<Value>> = lines.collect();
    Some(
        json!({"account": period.account, "from": period.from, "to": period.to,
        "currency": statement.currency.code(), "lines": lines?,
        "opening": decimal(statement.currency, statement.opening),
        "closing": decimal(statement.currency, statement.closing)}),
    )
}
