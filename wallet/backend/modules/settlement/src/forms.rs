// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a batch looks like as a page (STL-036).

use kit_document::{Field, Form, Look, Part, Shape};

const fn sum(name: &'static str) -> Field {
    Field::new(name, Shape::Money)
}

/// A batch with its sums and lines.
pub const BATCH: Form = Form {
    name: "batch",
    look: Look::Sheet,
    parts: &[
        Part::Fields(&[
            Field::new("batch", Shape::Text).at("id"),
            Field::new("state", Shape::Word),
            Field::new("day", Shape::Day).at("businessDate").maybe(),
            Field::new("cut", Shape::Moment).at("cutAt").maybe(),
            Field::new("paid", Shape::Moment).at("paidAt").maybe(),
            sum("gross"),
            sum("fees"),
            sum("taxes"),
            sum("refunds"),
            sum("chargebacks"),
            sum("corrections"),
            Field::new("carried_in", Shape::Money).at("carriedIn"),
            Field::new("reserve_released", Shape::Money).at("reserveReleased"),
            Field::new("debt_recovered", Shape::Money).at("debtRecovered"),
            Field::new("reserve_kept", Shape::Money).at("reserveKept"),
            sum("charge"),
            sum("payout"),
            Field::new("carried_out", Shape::Money).at("carriedOut"),
        ]),
        Part::Table(
            "lines",
            &[
                Field::new("posted", Shape::Moment).at("postedAt").share(3),
                Field::new("kind", Shape::Word).share(3),
                Field::new("reference", Shape::Text).share(4),
                Field::new("order", Shape::Text)
                    .at("orderReference")
                    .share(3)
                    .maybe(),
                Field::new("gross", Shape::Money).share(3),
                Field::new("fee", Shape::Money),
                Field::new("tax", Shape::Money),
                Field::new("net", Shape::Money).share(3),
            ],
        ),
    ],
    // Names of the system, which the table with values holds.
    unprinted: &[
        "agreementId",
        "agreementVersion",
        "counterparty",
        "partyId",
        "kind",
        "accountId",
        "seqFrom",
        "seqTo",
        "lineCount",
        "linesHash",
        "warnings",
        "attempt",
        "movementId",
        "closedAt",
    ],
};
