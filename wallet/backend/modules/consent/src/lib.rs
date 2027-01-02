// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Consent and Privacy.
//!
//! Other modules see [`ConsentApi`], its types and [`ConsentError`]. The operations stand in
//! `docs/modules/consent.md`.

mod deletion;
mod fault;
mod give;
mod hold;
mod holders;
mod incident;
mod informed;
mod interface;
mod jobs;
mod module;
mod notices;
mod once;
mod parts;
mod ports;
mod privacy;
mod queries;
mod reads;
mod register;
mod retention;
mod secrets;

pub use holders::{Action, CATEGORIES, Holders, Item, RetentionRule};
pub use incident::{Due, StepRule};
pub use interface::*;
pub use module::ConsentModule;
pub use ports::{Answer, Outside, Person, Ports, Settings, Text};
pub use register::{Processing, holders_of_data};
pub use secrets::Secrets;

use kit_contract::{Code, UuidText};
use kit_db::Migration;
use kit_errors::codes::consent::Consent as Codes;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "consent"
);

kit_events::published!(ConsentEvent: source = "consent", module = crate::Storage, subscribers = [
    "insights" => ["consent.withdrawn.v1", "consent.expired.v1"],
    "marketplace" => ["consent.withdrawn.v1"],
    "messages" => [
        "consent.withdrawn.v1",
        "consent.expired.v1",
        "consent.privacyRequestReceived.v1",
        "consent.privacyRequestFinished.v1",
        "consent.dataErased.v1",
        "consent.partRequested.v1",
    ],
    "parties" => [
        "consent.given.v1",
        "consent.withdrawn.v1",
        "consent.expired.v1",
        "consent.holdPlaced.v1",
        "consent.holdLifted.v1",
    ],
    "reporting" => ["consent.dataErased.v1"],
]);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        130,
        "0130_consent",
        include_str!("../../../migrations/0130_consent.sql"),
    ),
    Migration::new(
        131,
        "0131_consent_retention",
        include_str!("../../../migrations/0131_consent_retention.sql"),
    ),
    Migration::new(
        132,
        "0132_consent_deletion",
        include_str!("../../../migrations/0132_consent_deletion.sql"),
    ),
    Migration::new(
        133,
        "0133_consent_incidents",
        include_str!("../../../migrations/0133_consent_incidents.sql"),
    ),
    Migration::new(
        459,
        "0459_consent_incident_receivers",
        include_str!("../../../migrations/0459_consent_incident_receivers.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum ConsentError(Codes) {
        /// Withdrawal of an acceptance.
        NotWithdrawable = NOT_WITHDRAWABLE, FailedPrecondition, No;
        /// An old text version was shown.
        TextOutdated { current_version: Code } = TEXT_OUTDATED, FailedPrecondition, No;
        /// Approval or proof wrong or used.
        ProofInvalid = PROOF_INVALID, FailedPrecondition, No;
        /// `must_accept` date passed.
        TermsNotAccepted = TERMS_NOT_ACCEPTED, FailedPrecondition, No;
        /// Requester not proven.
        IdentityNotConfirmed = IDENTITY_NOT_CONFIRMED, FailedPrecondition, No;
        /// Same type is open.
        RequestAlreadyOpen { request_id: UuidText } = REQUEST_ALREADY_OPEN, FailedPrecondition, No;
        /// A category has no full rule.
        RetentionIncomplete = RETENTION_INCOMPLETE, FailedPrecondition, No;
        /// Receiver outside the allowed places.
        LocationNotAllowed = LOCATION_NOT_ALLOWED, FailedPrecondition, No;
        /// Consent of a minor without guardian.
        GuardianRequired = GUARDIAN_REQUIRED, FailedPrecondition, No;
        /// A module refuses a use for want of consent.
        ConsentMissing = CONSENT_MISSING, FailedPrecondition, No;
        /// Unknown record or request, or of another party.
        RecordNotFound = RECORD_NOT_FOUND, FailedPrecondition, No;
        /// Deletion against a legal hold.
        HoldActive = HOLD_ACTIVE, FailedPrecondition, No;
        /// Change outside §3.
        IllegalStateChange = ILLEGAL_STATE_CHANGE, FailedPrecondition, No;
        /// Copy file no longer kept.
        FileExpired = FILE_EXPIRED, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`ConsentApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};
    use kit_errors::codes::consent::Consent as Codes;

    use crate::{CASES, ConsentError, OPERATIONS};

    /// Codes that no operation gives: the terms rule is applied by the modules that move
    /// money, the retention job and the activation of connectors have no operation here, and
    /// a missing consent is refused by the module that wants the use.
    const ELSEWHERE: &[kit_errors::Code] = &[
        Codes::TERMS_NOT_ACCEPTED.code(),
        Codes::RETENTION_INCOMPLETE.code(),
        Codes::LOCATION_NOT_ALLOWED.code(),
        Codes::CONSENT_MISSING.code(),
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, ConsentError>(bench, OPERATIONS, CASES, ELSEWHERE).await
    }
}
