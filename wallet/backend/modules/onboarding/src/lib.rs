// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Onboarding and Identity Checks.
//!
//! Other modules see [`OnboardingApi`], its types and [`OnboardingError`]. The operations stand in
//! `docs/modules/onboarding.md`.

mod activate;
mod advance;
mod app;
mod assisted;
mod checks;
mod closing;
mod closing_run;
mod fault;
mod interface;
mod linking;
mod measures;
mod module;
mod once;
mod periodic;
mod phone_step;
mod ports;
mod ports_people;
mod queries;
mod related;
mod review_approval;
mod rules;
mod secrets;
mod staff;
mod standing;
mod start;
mod step_data;
mod submit;
mod sweep;
mod tell;
mod upload;
mod views;

pub use interface::*;
pub use module::OnboardingModule;
pub use ports::{
    CheckAnswer, CheckRequest, Checks, Consents, EndStep, Identity, JourneyRule, Leaving, Messages,
    MinorRule, Notice, Pack, Parties, Ports, ReviewRating, Rules, ScreenResult, Screening,
    Settings, Silent, Staff, Vault, Wallets,
};
pub use ports_people::{Agents, BankCustomer, BankLink, Business, Relations};
pub use rules::{check_journey, levels_defined};
pub use secrets::Secrets;

use kit_db::Migration;
use kit_errors::codes::onboarding::Onboarding as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        150,
        "0150_onboarding",
        include_str!("../../../migrations/0150_onboarding.sql"),
    ),
    Migration::new(
        151,
        "0151_onboarding_closing",
        include_str!("../../../migrations/0151_onboarding_closing.sql"),
    ),
    Migration::new(
        152,
        "0152_onboarding_data_review",
        include_str!("../../../migrations/0152_onboarding_data_review.sql"),
    ),
    Migration::new(
        153,
        "0153_onboarding_linking",
        include_str!("../../../migrations/0153_onboarding_linking.sql"),
    ),
    Migration::new(
        154,
        "0154_onboarding_related",
        include_str!("../../../migrations/0154_onboarding_related.sql"),
    ),
    Migration::new(
        383,
        "0383_onboarding_review_approval",
        include_str!("../../../migrations/0383_onboarding_review_approval.sql"),
    ),
    Migration::new(
        463,
        "0463_onboarding_silent",
        include_str!("../../../migrations/0463_onboarding_silent.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "onboarding"
);

/// Why the module reads what a person wrote.
struct Within;

impl kit_class::Purpose for Within {
    fn name(&self) -> &'static str {
        "onboard"
    }
}

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum OnboardingError(Codes) {
        /// A journey breaks a country rule.
        JourneyInvalid { rule: kit_contract::Code } = JOURNEY_INVALID, FailedPrecondition, No;
        /// A step for a final application.
        ApplicationEnded = APPLICATION_ENDED, FailedPrecondition, No;
        /// Wrong or expired code.
        CodeInvalid = CODE_INVALID, FailedPrecondition, No;
        /// Too many codes.
        CodeLimit = CODE_LIMIT, FailedPrecondition, No;
        /// A step before its predecessor.
        StepOrder = STEP_ORDER, FailedPrecondition, No;
        /// Too many identity checks today.
        CheckLimit = CHECK_LIMIT, FailedPrecondition, No;
        /// Device below `AL2`.
        RemoteCheckNotPossible = REMOTE_CHECK_NOT_POSSIBLE, FailedPrecondition, No;
        /// Upload failed or image unreadable.
        ImageNotUsable = IMAGE_NOT_USABLE, FailedPrecondition, No;
        /// A relationship already exists.
        SignInInstead = SIGN_IN_INSTEAD, FailedPrecondition, No;
        /// Bank data ambiguous or wrong.
        LinkNotPossible = LINK_NOT_POSSIBLE, FailedPrecondition, No;
        /// Daily limit of the agent.
        AssistedLimit = ASSISTED_LIMIT, FailedPrecondition, No;
        /// Too young or guardian missing.
        AgeNotAllowed = AGE_NOT_ALLOWED, FailedPrecondition, No;
        /// Obligations are open.
        ClosureBlocked { obligations: Vec<crate::OnboardingObligation> } = CLOSURE_BLOCKED, FailedPrecondition, No;
        /// Final refusal after checks.
        ApplicationRefused = APPLICATION_REFUSED, FailedPrecondition, No;
        /// A service is down; the step waits.
        CheckNotAvailable = CHECK_NOT_AVAILABLE, FailedPrecondition, No;
        /// The application is not in `review`, or preparer and approver are the same.
        DecisionNotAllowed = DECISION_NOT_ALLOWED, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`OnboardingApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, OnboardingError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, OnboardingError>(bench, OPERATIONS, CASES, &[]).await
    }
}
