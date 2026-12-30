// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the fact sheet, the contract and the guarantee look like (LND-030, LND-036, LND-104).

use kit_document::{Field, Form, Look, Part, Shape};

const LINES: &[Field] = &[
    Field::new("n", Shape::Count).share(1),
    Field::new("due", Shape::Day),
    Field::new("principal", Shape::Minor),
    Field::new("interest", Shape::Minor),
    Field::new("fees", Shape::Minor),
    Field::new("outstanding", Shape::Minor),
];

const FIGURES: &[Field] = &[
    Field::new("product", Shape::Text),
    Field::new("amount", Shape::Minor).at("offer.amount"),
    Field::new("paid_out", Shape::Minor).at("offer.paid_out"),
    Field::new("total_cost", Shape::Minor).at("offer.total_cost"),
    Field::new("yearly_cost", Shape::Percent).at("offer.yearly_cost"),
    Field::new("cost_method", Shape::Word).at("offer.cost_method"),
    Field::new("term", Shape::Count).at("offer.term"),
    Field::new("payout_day", Shape::Day).at("offer.planned_payout"),
    Field::new("cancellation_days", Shape::Count).at("offer.cancellation_days"),
    Field::new("penalty", Shape::Word).at("offer.penalty_text_code"),
];

/// Beside the figures: names of the system and what the offer itself says.
const UNPRINTED: &[&str] = &[
    "language",
    "payout_target",
    "product_version",
    "offer.application_id",
    "offer.currency",
    "offer.first_due_days",
    "offer.validity_days",
    "offer.needs_guarantor",
    "offer.schedule.pay",
    "offer.schedule.capped",
];

/// The fact sheet of an offer: one page before the signature.
pub const FACT_SHEET: Form = Form {
    name: "fact_sheet",
    look: Look::Sheet,
    parts: &[
        Part::Fields(FIGURES),
        Part::Table("offer.schedule", LINES),
        Part::Heading("late"),
        Part::Text("late_text"),
        Part::Heading("cancel"),
        Part::Text("cancel_text"),
        Part::Heading("complain"),
        Part::Text("complain_text"),
    ],
    unprinted: UNPRINTED,
};

/// The contract, from the same content as the fact sheet.
pub const CONTRACT: Form = Form {
    name: "loan_contract",
    look: Look::Sheet,
    parts: &[
        Part::Text("body"),
        Part::Fields(FIGURES),
        Part::Fields(&[
            Field::new("version", Shape::Count).at("product_version"),
            Field::new("payout_to", Shape::Text)
                .at("payout_target")
                .maybe(),
            Field::new("application", Shape::Text).at("offer.application_id"),
        ]),
        Part::Table("offer.schedule", LINES),
        Part::Heading("terms"),
        Part::Text("terms_text"),
        Part::Heading("late"),
        Part::Text("late_text"),
        Part::Heading("cancel"),
        Part::Text("cancel_text"),
        Part::Heading("complain"),
        Part::Text("complain_text"),
    ],
    unprinted: UNPRINTED,
};

/// The guarantee that a guarantor reads before the answer.
pub const GUARANTEE: Form = Form {
    name: "guarantee",
    look: Look::Sheet,
    parts: &[
        Part::Text("body"),
        Part::Fields(&[
            Field::new("borrower", Shape::Text).at("borrower_name"),
            Field::new("amount", Shape::Minor),
            Field::new("total_to_pay", Shape::Minor),
            Field::new("most_owed", Shape::Minor),
            Field::new("yearly_cost", Shape::Percent),
            Field::new("asked_when", Shape::Word).at("asked_when_code"),
            Field::new("withdraw", Shape::Word).at("withdraw_code"),
            Field::new("valid_until", Shape::Moment),
        ]),
        Part::Table("instalments", LINES),
    ],
    unprinted: &[
        "contract_ref",
        "guarantee_ref",
        "instalments.pay",
        "instalments.capped",
    ],
};
