// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lending.
//!
//! Other modules see [`LendingApi`], its types and [`LendingError`]. The operations stand in
//! `docs/modules/lending.md`.

mod accepting;
mod access;
pub mod accrual;
mod advance;
mod allowance;
mod answering;
mod application;
mod arrears;
mod auto;
mod bureau;
mod cancelling;
mod closing;
mod codes;
mod collecting;
pub mod cost;
mod cover;
mod day_end;
mod deciding;
pub mod decision;
mod exposure;
mod fault;
mod fee;
mod following;
pub mod forms;
mod guarantee;
mod guarantee_view;
mod hardship;
mod interface;
mod lender;
mod loan;
mod loans;
pub mod modes;
mod module;
mod offer;
mod once;
mod parts;
mod payout;
mod penalty;
pub mod ports;
pub mod product;
mod products;
mod providing;
mod queries;
mod quiet;
mod reading;
mod repayment;
mod row;
pub mod schedule;
mod shortening;
mod signing_off;
mod staffing;
mod submit;
mod upkeep;
mod uses;
mod wide;

pub use codes::CodeKey;
pub use exposure::Reservation;
pub use interface::*;
pub use parts::{LendingModule, Parts};

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "lending"
);

kit_events::published!(LendingEvent: source = "lending", module = crate::Storage, subscribers = [
    "messages" => [
        "lending.applicationReceived.v1",
        "lending.offerMade.v1",
        "lending.refused.v1",
        "lending.disbursed.v1",
        "lending.disbursementFailed.v1",
        "lending.instalmentDue.v1",
        "lending.overdue.v1",
        "lending.repaid.v1",
        "lending.cancelled.v1",
        "lending.hardshipRequested.v1",
        "lending.hardshipDecided.v1",
        "lending.restructured.v1",
        "lending.guarantorNotice.v1",
    ],
]);

use kit_contract::Code;
use kit_db::Migration;
use kit_errors::codes::lending::Lending as Codes;
use kit_ids::ApplicationId;
use kit_money::Money;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        250,
        "0250_lending",
        include_str!("../../../migrations/0250_lending.sql"),
    ),
    Migration::new(
        251,
        "0251_lending_exposure",
        include_str!("../../../migrations/0251_lending_exposure.sql"),
    ),
    Migration::new(
        252,
        "0252_lending_application",
        include_str!("../../../migrations/0252_lending_application.sql"),
    ),
    Migration::new(
        253,
        "0253_lending_offer",
        include_str!("../../../migrations/0253_lending_offer.sql"),
    ),
    Migration::new(
        254,
        "0254_lending_loan",
        include_str!("../../../migrations/0254_lending_loan.sql"),
    ),
    Migration::new(
        255,
        "0255_lending_repayment",
        include_str!("../../../migrations/0255_lending_repayment.sql"),
    ),
    Migration::new(
        256,
        "0256_lending_day_end",
        include_str!("../../../migrations/0256_lending_day_end.sql"),
    ),
    Migration::new(
        257,
        "0257_lending_writeoff",
        include_str!("../../../migrations/0257_lending_writeoff.sql"),
    ),
    Migration::new(
        258,
        "0258_lending_rest",
        include_str!("../../../migrations/0258_lending_rest.sql"),
    ),
    Migration::new(
        259,
        "0259_lending_repaying",
        include_str!("../../../migrations/0259_lending_repaying.sql"),
    ),
    Migration::new(
        410,
        "0410_lending_guarantee",
        include_str!("../../../migrations/0410_lending_guarantee.sql"),
    ),
    Migration::new(
        411,
        "0411_lending_bureau",
        include_str!("../../../migrations/0411_lending_bureau.sql"),
    ),
    Migration::new(
        412,
        "0412_lending_provider",
        include_str!("../../../migrations/0412_lending_provider.sql"),
    ),
    Migration::new(
        541,
        "0541_lending_final",
        include_str!("../../../migrations/0541_lending_final.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing, except that a submission
    /// without consent for the bureau leaves the application `submitted` (LND-013).
    pub enum LendingError(Codes) passes parties::PartyError {
        /// Unknown, withdrawn or closed product.
        ProductNotAvailable = PRODUCT_NOT_AVAILABLE, NotFound, No;
        /// State, age, level or segment: the condition and the step that removes it.
        NotEligible { condition: Code, next_step: Code } = NOT_ELIGIBLE, FailedPrecondition, NewIntention;
        /// Outside the product: the allowed range.
        AmountOrTermOutOfRange { amount_min: Money, amount_max: Money, term_min: u32, term_max: u32 } = AMOUNT_OR_TERM_OUT_OF_RANGE, InvalidArgument, NewIntention;
        /// Limit across loans reached: the amount still possible.
        ExposureLimit { possible: Money } = EXPOSURE_LIMIT, FailedPrecondition, No;
        /// Open application of the product.
        ApplicationOpen { application_id: ApplicationId } = APPLICATION_OPEN, FailedPrecondition, No;
        /// No consent for the bureau.
        BureauConsentRequired = BUREAU_CONSENT_REQUIRED, FailedPrecondition, NewIntention;
        /// Validity passed.
        OfferExpired = OFFER_EXPIRED, FailedPrecondition, No;
        /// Fact sheet not opened.
        OfferNotOpened = OFFER_NOT_OPENED, FailedPrecondition, NewIntention;
        /// Hash differs.
        ContractMismatch = CONTRACT_MISMATCH, FailedPrecondition, NewIntention;
        /// Notice too late.
        CancellationPeriodOver = CANCELLATION_PERIOD_OVER, FailedPrecondition, No;
        /// Loan `repaid` or `cancelled`.
        LoanClosed = LOAN_CLOSED, FailedPrecondition, No;
        /// More than what settles the loan.
        AboveSettlement = ABOVE_SETTLEMENT, InvalidArgument, NewIntention;
        /// Product forbids a part payment.
        PartialNotAllowed = PARTIAL_NOT_ALLOWED, FailedPrecondition, NewIntention;
        /// Own code, minor, not identified or not active.
        GuarantorNotEligible = GUARANTOR_NOT_ELIGIBLE, FailedPrecondition, No;
        /// Staff decide own or related case.
        OwnOrRelatedCase = OWN_OR_RELATED_CASE, PermissionDenied, No;
        /// Above the role limit.
        StaffLimit = STAFF_LIMIT, PermissionDenied, No;
        /// A request is open.
        HardshipOpen = HARDSHIP_OPEN, FailedPrecondition, No;
        /// Checks of a product failed: every failed check.
        ProductInvalid { failed: Vec<Code>, example_amount: Money, example_term: u32 } = PRODUCT_INVALID, InvalidArgument, No;
        /// No sent record or dispute already open.
        RecordNotDisputable = RECORD_NOT_DISPUTABLE, FailedPrecondition, No;
        /// Store rule or channel of the product: the other channels.
        ChannelNotAllowed { channels: Vec<Code> } = CHANNEL_NOT_ALLOWED, FailedPrecondition, No;
        /// `loan_provider` down.
        ProviderUnavailable = PROVIDER_UNAVAILABLE, FailedPrecondition, NewIntention;
        /// Provider cannot do this.
        CapabilityMissing = CAPABILITY_MISSING, FailedPrecondition, No;
        /// Approval no longer holds.
        ConditionsChanged = CONDITIONS_CHANGED, FailedPrecondition, NewIntention;
    }
}

/// The checks that every implementation of [`LendingApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, LendingError, OPERATIONS};

    /// Codes that no operation gives.
    const ELSEWHERE: &[crate::Codes] = &[
        // The check of a product runs when `configuration` submits a version (LND-002).
        crate::Codes::PRODUCT_INVALID,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE
            .iter()
            .map(|code| kit_errors::Registered::from(*code).code())
            .collect();
        run_all::<_, LendingError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
