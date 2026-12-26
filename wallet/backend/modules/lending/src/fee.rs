// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fees of a product, and whether it takes a guarantor.

use kit_money::Ppm;

/// `guarantor` of a product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuarantorNeed {
    /// No guarantor.
    None,
    /// The borrower may invite one.
    Optional,
    /// No loan without one.
    Required,
}

/// The value of a fee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeeValue {
    /// An amount in the smallest unit.
    Fixed(i64),
    /// A share of the amount borrowed.
    Share(Ppm),
}

/// A fee of a product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fee {
    /// Its value.
    pub value: FeeValue,
    /// Whether it is charged with every instalment; otherwise it is taken at payout.
    pub with_instalment: bool,
}

/// A condition of `lending.appStoreRules`: what the app of one store may not offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreRule {
    /// The store.
    pub store: String,
    /// Refused above this yearly cost.
    pub cost_above: Option<Ppm>,
    /// Refused where the whole amount can fall due within these days.
    pub repaid_within_days: Option<u32>,
}
