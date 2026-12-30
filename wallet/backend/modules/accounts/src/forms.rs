// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What statements, letters and receipts look like (ACC-040, ACC-050, ACC-056). The names of the
//! holder and of the account on them come from the port `Papers`.

use kit_document::{Field, Form, Look, Part, Shape};

use crate::AccountDocumentKind;

const HOLDER: Field = Field::new("holder", Shape::Text);
const NUMBER: Field = Field::new("number", Shape::Text);
const ISSUED: Field = Field::new("issued_at", Shape::Moment);

const STATEMENT: Form = Form {
    name: "statement",
    look: Look::Sheet,
    parts: &[
        Part::Fields(&[
            HOLDER,
            NUMBER,
            Field::new("from", Shape::Day),
            Field::new("to", Shape::Day),
            Field::new("opening", Shape::Amount),
            Field::new("closing", Shape::Amount),
            ISSUED,
        ]),
        Part::Table(
            "lines",
            &[
                Field::new("booked_at", Shape::Moment).share(3),
                Field::new("type", Shape::Word).share(3),
                Field::new("name", Shape::Text).share(4).maybe(),
                Field::new("reference", Shape::Text).share(3),
                Field::new("direction", Shape::Word),
                Field::new("amount", Shape::Amount).share(3),
                Field::new("fee", Shape::Amount),
                Field::new("tax", Shape::Amount),
                Field::new("balance", Shape::Amount).share(3),
            ],
        ),
        Part::Code,
    ],
    unprinted: &[],
};

const PROOF: Form = Form {
    name: "account_proof",
    look: Look::Sheet,
    parts: &[
        Part::Text("body"),
        Part::Fields(&[HOLDER, NUMBER, Field::new("currency", Shape::Text), ISSUED]),
        Part::Code,
    ],
    unprinted: &["from", "to"],
};

const CERTIFICATE: Form = Form {
    name: "balance_certificate",
    look: Look::Sheet,
    parts: &[
        Part::Text("body"),
        Part::Fields(&[
            HOLDER,
            NUMBER,
            Field::new("balance", Shape::Amount),
            Field::new("as_of", Shape::Moment),
            ISSUED,
        ]),
        Part::Code,
    ],
    unprinted: &["from", "to"],
};

/// The receipt of a payment, as PDF and as picture.
pub const RECEIPT: Form = Form {
    name: "receipt",
    look: Look::Sheet,
    parts: &[
        Part::Fields(&[
            Field::new("amount", Shape::Minor),
            Field::new("fee", Shape::Minor),
            Field::new("tax", Shape::Minor),
            Field::new("state", Shape::Word),
            Field::new("parties", Shape::List),
            Field::new("reference", Shape::Text),
            Field::new("network_ref", Shape::Text).maybe(),
            Field::new("booked_at", Shape::Moment).maybe(),
            ISSUED,
        ]),
        Part::Code,
    ],
    // The short code stands below the QR code.
    unprinted: &["movement", "short_code"],
};

/// The form of a paper of this kind.
#[must_use]
pub const fn form_of(kind: AccountDocumentKind) -> Form {
    match kind {
        AccountDocumentKind::Statement => STATEMENT,
        AccountDocumentKind::Receipt => RECEIPT,
        AccountDocumentKind::AccountProof => PROOF,
        AccountDocumentKind::BalanceCertificate => CERTIFICATE,
    }
}
