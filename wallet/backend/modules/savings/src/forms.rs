// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the certificate of a deposit looks like (SAV-033).

use kit_document::{Field, Form, Look, Part, Shape};
use serde_json::{Value, json};

use crate::deposit_row::Deposit;

/// The certificate. The program adds the name of the owner as `holder`.
pub const CERTIFICATE: Form = Form {
    name: "deposit_certificate",
    look: Look::Sheet,
    parts: &[
        Part::Text("body"),
        Part::Fields(&[
            Field::new("holder", Shape::Text),
            Field::new("deposit", Shape::Text),
            Field::new("product", Shape::Text),
            Field::new("amount", Shape::Minor),
            Field::new("rate", Shape::Percent),
            Field::new("early_rate", Shape::Percent),
            Field::new("opened_on", Shape::Day),
            Field::new("matures_on", Shape::Day),
            Field::new("choice", Shape::Word),
        ]),
        Part::Code,
    ],
    // It stands below the code.
    unprinted: &["code"],
};

/// Everything that the module knows of the certificate.
pub(crate) fn certificate(deposit: &Deposit) -> Value {
    json!({"deposit": deposit.id, "product": deposit.product_code, "amount": deposit.amount,
        "currency": deposit.currency, "rate": deposit.rate_ppm,
        "early_rate": deposit.early_rate_ppm, "opened_on": deposit.opened_on,
        "matures_on": deposit.matures_on, "choice": deposit.choice,
        "code": deposit.verification_code})
}
