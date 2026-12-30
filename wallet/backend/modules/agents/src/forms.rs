// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the commission statement looks like (AGT-075).

use kit_document::{Field, Form, Look, Part, Shape};

/// The items of a month. The program adds the name of the agent as `agent`.
pub const COMMISSION: Form = Form {
    name: "commission",
    look: Look::Sheet,
    parts: &[
        Part::Fields(&[
            Field::new("agent", Shape::Text),
            Field::new("period", Shape::Text),
        ]),
        Part::Table(
            "lines",
            &[
                Field::new("item", Shape::Text).at("itemId").share(4),
                Field::new("gross", Shape::Money),
                Field::new("tax", Shape::Money),
                Field::new("net", Shape::Money),
                Field::new("state", Shape::Word),
                Field::new("payout", Shape::Text)
                    .at("payoutMovementId")
                    .share(4)
                    .maybe(),
            ],
        ),
    ],
    unprinted: &["lines.outletId"],
};
