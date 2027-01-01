// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Codes of the network and the reason that each of them suggests. A code that is not here keeps
//! its class and gets the general reason (`CNX-061`).

/// The reasons of the external code set of ISO 20022 that say why nothing was carried out.
pub const REFUSALS: &[(&str, &str)] = &[
    ("AC01", "ACCOUNT_INVALID"),
    ("AC03", "ACCOUNT_INVALID"),
    ("AC04", "ACCOUNT_CLOSED"),
    ("AC06", "ACCOUNT_BLOCKED"),
    ("AC07", "ACCOUNT_CLOSED"),
    ("AG01", "NOT_PERMITTED"),
    ("AM02", "LIMIT_EXCEEDED"),
    ("AM04", "FUNDS_INSUFFICIENT"),
    ("AM05", "DUPLICATE"),
    ("AM14", "LIMIT_EXCEEDED"),
    ("BE01", "NAME_MISMATCH"),
    ("RC01", "INSTITUTION_UNKNOWN"),
];

/// The codes that ask to try later: nothing was taken over.
pub const BUSY: &[&str] = &["AB08", "AB09"];
