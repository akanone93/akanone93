// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Merchants, their shops and tills, and how they are paid.
//!
//! Other modules see [`MerchantApi`], its types and [`MerchantError`]. The operations stand in
//! `docs/modules/merchants.md`.

mod closing;
mod codes;
mod core;
mod fault;
pub mod forms;
mod interface;
mod merchants;
mod module;
mod names;
mod news;
mod once;
mod online;
mod papers;
mod people;
mod ports;
mod queries;
mod reading;
mod receipt;
mod refunds;
mod selling;
mod tend;
mod uses;
mod values;

pub use interface::*;
pub use module::MerchantModule;
pub use news::{Disputed, Terms};
pub use online::{ShopCall, ShopCaller};
pub use ports::{
    Answer, Application, Authority, BatchAsk, Batches, CardNews, Charge, Errand, Funds, Moved,
    Notice, Outside, Paper, RefundOrder, Sale, Stand, Started, TillSale, Unanswered,
};
pub use values::{Category, PaperRule, RiskValues, Values};

kit_db::module!(
    /// The module of this crate.
    pub Storage = "merchants"
);

use kit_db::Migration;
use kit_errors::codes::merchants::Merchants as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        440,
        "0440_merchants",
        include_str!("../../../migrations/0440_merchants.sql"),
    ),
    Migration::new(
        441,
        "0441_merchants_people",
        include_str!("../../../migrations/0441_merchants_people.sql"),
    ),
    Migration::new(
        442,
        "0442_merchants_payments",
        include_str!("../../../migrations/0442_merchants_payments.sql"),
    ),
    Migration::new(
        443,
        "0443_merchants_refunds",
        include_str!("../../../migrations/0443_merchants_refunds.sql"),
    ),
    Migration::new(
        444,
        "0444_merchants_online",
        include_str!("../../../migrations/0444_merchants_online.sql"),
    ),
    Migration::new(
        445,
        "0445_merchants_reading",
        include_str!("../../../migrations/0445_merchants_reading.sql"),
    ),
    Migration::new(
        507,
        "0507_merchants_opening",
        include_str!("../../../migrations/0507_merchants_opening.sql"),
    ),
    Migration::new(
        517,
        "0517_merchants_place",
        include_str!("../../../migrations/0517_merchants_place.sql"),
    ),
    Migration::new(
        521,
        "0521_merchants_papers",
        include_str!("../../../migrations/0521_merchants_papers.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum MerchantError(Codes) {
        /// The same identity has a merchant already.
        MerchantExists = MERCHANT_EXISTS, AlreadyExists, No;
        /// Nobody may sell this here.
        CategoryForbidden = CATEGORY_FORBIDDEN, FailedPrecondition, No;
        /// Too many shops or tills.
        StructureLimit = STRUCTURE_LIMIT, ResourceExhausted, No;
        /// No open shift, or one is open already.
        ShiftRequired = SHIFT_REQUIRED, FailedPrecondition, No;
        /// The name of another, or a reserved one.
        NameNotAllowed = NAME_NOT_ALLOWED, FailedPrecondition, No;
        /// The merchant takes no payments.
        MerchantNotAvailable = MERCHANT_NOT_AVAILABLE, FailedPrecondition, No;
        /// Expired, used, cancelled, void or unknown.
        CodeNotPayable = CODE_NOT_PAYABLE, FailedPrecondition, No;
        /// Above the right or the limit of the person.
        RefundNotPermitted = REFUND_NOT_PERMITTED, FailedPrecondition, No;
        /// The period is over.
        RefundTooLate = REFUND_TOO_LATE, FailedPrecondition, No;
        /// The merchant has too little money.
        RefundNotFunded = REFUND_NOT_FUNDED, FailedPrecondition, No;
        /// The time to answer is over.
        DisputeDeadlinePassed = DISPUTE_DEADLINE_PASSED, FailedPrecondition, No;
        /// Not while the merchant is restricted.
        MerchantRestricted = MERCHANT_RESTRICTED, FailedPrecondition, No;
        /// Something must be settled first.
        ObligationsOpen = OBLIGATIONS_OPEN, FailedPrecondition, No;
        /// The same reference with another content.
        OrderConflict = ORDER_CONFLICT, AlreadyExists, No;
        /// Signature, time, nonce, scope or address; never which.
        PartnerRequestRefused = PARTNER_REQUEST_REFUSED, PermissionDenied, No;
        /// Outside the bounds of a link, a till or a key.
        AmountNotAllowed = AMOUNT_NOT_ALLOWED, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`MerchantApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, MerchantError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, MerchantError>(bench, OPERATIONS, CASES, &[]).await
    }
}
