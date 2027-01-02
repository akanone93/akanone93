// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Partner Marketplace.
//!
//! Other modules see [`MarketApi`], its types and [`MarketError`]. The operations stand in
//! `docs/modules/marketplace.md`.

mod access;
mod address;
mod api;
mod apps;
mod campaigns;
mod closure;
mod coupons;
mod data;
mod ending;
mod fault;
mod interface;
mod keys;
mod listing;
mod mandates;
mod module;
mod movements;
mod notices;
mod offers;
mod once;
mod others;
mod paid;
mod partners;
mod payments;
mod points;
mod ports;
mod queries;
mod referrals;
mod refunds;
mod review;
mod rewards;
mod rollout;
mod server;
mod settings;
mod sheet;
mod standing;
mod stop;
mod sweep;
mod test_area;

pub use campaigns::{
    Audience, Benefit, Campaigns, CouponTerms, OfferTerms, PointRate, Profile, Worth,
};
pub use fault::Fault;
pub use interface::*;
pub use keys::PartnerCall;
pub use module::MarketModule;
pub use movements::Submission;
pub use others::{
    ChargeAsk, Consents, Engine, MandateAsk, Notice, Notices, People, Quote, QuoteAsk, RefundAsk,
    RewardAsk, RewardKind, Sent, Tie,
};
pub use ports::{Alert, Company, Organisation, Outside, Standing, Submitted, Unavailable};
pub use rewards::{Completed, Linked};
pub use settings::{RankingFact, RankingRule, Settings, Thresholds};
pub use stop::HealthReport;

use kit_db::Migration;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "market"
);
use kit_errors::codes::marketplace::Marketplace as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        330,
        "0330_marketplace",
        include_str!("../../../migrations/0330_marketplace.sql"),
    ),
    Migration::new(
        331,
        "0331_marketplace_apps",
        include_str!("../../../migrations/0331_marketplace_apps.sql"),
    ),
    Migration::new(
        332,
        "0332_marketplace_test_health",
        include_str!("../../../migrations/0332_marketplace_test_health.sql"),
    ),
    Migration::new(
        333,
        "0333_marketplace_access",
        include_str!("../../../migrations/0333_marketplace_access.sql"),
    ),
    Migration::new(
        334,
        "0334_marketplace_payments",
        include_str!("../../../migrations/0334_marketplace_payments.sql"),
    ),
    Migration::new(
        335,
        "0335_marketplace_mandates",
        include_str!("../../../migrations/0335_marketplace_mandates.sql"),
    ),
    Migration::new(
        336,
        "0336_marketplace_offers",
        include_str!("../../../migrations/0336_marketplace_offers.sql"),
    ),
    Migration::new(
        337,
        "0337_marketplace_points_coupons",
        include_str!("../../../migrations/0337_marketplace_points_coupons.sql"),
    ),
    Migration::new(
        338,
        "0338_marketplace_referrals",
        include_str!("../../../migrations/0338_marketplace_referrals.sql"),
    ),
    Migration::new(
        339,
        "0339_marketplace_partner_pages",
        include_str!("../../../migrations/0339_marketplace_partner_pages.sql"),
    ),
    Migration::new(
        505,
        "0505_marketplace_review",
        include_str!("../../../migrations/0505_marketplace_review.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// The samples of [`kit_contract::shared::closure::ClosureParticipant`] of this module.
pub const CLOSURE_CASES: &str = include_str!("../closure.json");

kit_events::published!(MarketEvent: source = "marketplace", module = crate::Storage, subscribers = [
    "consent" => ["market.partnerStatusChanged.v1"],
    "messages" => [
        "market.accessRemoved.v1",
        "market.benefitGranted.v1",
        "market.referralCompleted.v1",
        "market.pointsEarned.v1",
        "market.pointsExpiring.v1",
    ],
    "reporting" => [
        "market.pointsEarned.v1",
        "market.pointsRedeemed.v1",
        "market.benefitGranted.v1",
    ],
]);

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum MarketError(Codes) {
        /// Unknown partner or mini app.
        PartnerNotFound = PARTNER_NOT_FOUND, NotFound, No;
        /// Document, contact or account missing.
        ApplicationIncomplete = APPLICATION_INCOMPLETE, FailedPrecondition, No;
        /// An open partner for the organisation.
        PartnerExists = PARTNER_EXISTS, AlreadyExists, No;
        /// Partner suspended or mini app stopped.
        ServiceStopped = SERVICE_STOPPED, FailedPrecondition, No;
        /// Below the age limit.
        AgeLimit = AGE_LIMIT, FailedPrecondition, No;
        /// Scope not approved for the version.
        ScopeNotAllowed = SCOPE_NOT_ALLOWED, PermissionDenied, No;
        /// Expired, used or wrong partner.
        CodeInvalid = CODE_INVALID, FailedPrecondition, No;
        /// Same reference, other content.
        ReferenceConflict = REFERENCE_CONFLICT, AlreadyExists, No;
        /// Above the limit of the partner.
        PartnerLimit = PARTNER_LIMIT, FailedPrecondition, No;
        /// Expired, used, cancelled or foreign.
        RequestNotPayable = REQUEST_NOT_PAYABLE, FailedPrecondition, No;
        /// Above limit, ended or not allowed.
        MandateLimit = MANDATE_LIMIT, FailedPrecondition, No;
        /// Balance too low or below minimum.
        PointsNotEnough = POINTS_NOT_ENOUGH, FailedPrecondition, No;
        /// Unknown, expired, used up or not for this payment.
        CouponInvalid = COUPON_INVALID, InvalidArgument, No;
        /// Too many failures.
        CouponAttempts = COUPON_ATTEMPTS, ResourceExhausted, No;
        /// Ended, budget used up or person limit.
        OfferNotAvailable = OFFER_NOT_AVAILABLE, FailedPrecondition, No;
        /// Link used by an existing customer.
        ReferralNotEligible = REFERRAL_NOT_ELIGIBLE, FailedPrecondition, No;
        /// Rollout or open of an unapproved version.
        VersionNotApproved = VERSION_NOT_APPROVED, FailedPrecondition, No;
        /// Signature, time, replay or address.
        PartnerRequestRefused = PARTNER_REQUEST_REFUSED, PermissionDenied, No;
        /// Not paid or window closed.
        RefundNotPossible = REFUND_NOT_POSSIBLE, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`MarketApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, MarketError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, MarketError>(bench, OPERATIONS, CASES, &[]).await
    }
}
