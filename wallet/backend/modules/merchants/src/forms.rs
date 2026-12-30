// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the poster of a till looks like (MER-030). Its QR code is the payment code of the till.

use kit_document::{Field, Form, Look, Part, Shape};

/// The poster: how to pay, the shop, the code and the number for those who type.
pub const POSTER: Form = Form {
    name: "poster",
    look: Look::Poster,
    parts: &[
        Part::Fields(&[Field::new("name", Shape::Text)]),
        Part::Text("body"),
        Part::Code,
    ],
    // It stands below the code.
    unprinted: &["number"],
};
