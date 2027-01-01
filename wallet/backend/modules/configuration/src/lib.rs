// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Configuration of an institution: documents, releases, snapshots, features, notices and the
//! institution itself.
//!
//! Other modules see [`ConfigApi`], its types and [`ConfigError`]. Trait, types and the table
//! of operations are generated from `docs/modules/configuration.md` and
//! `proto/wallet/v1/configuration.proto`.

mod activate;
mod api;
mod attest;
mod base64;
pub mod brand;
pub mod calendar;
pub mod capabilities;
pub mod checks;
mod contrast;
pub mod features;
mod files;
pub mod first;
pub mod institution;
mod interface;
pub mod json;
pub mod keys;
mod life;
mod maintenance;
mod module;
mod owner;
pub mod pack;
mod package;
mod preview;
mod prices;
mod queries;
mod reader;
mod released;
pub mod retention;
mod schema;
mod sealed;
mod secret;
mod settings;
pub mod sign;
mod signing;
mod snapshots;
mod switch;
mod switched;
pub mod terms;
mod transfer;
mod validate;
pub mod values;
mod wire;

pub use interface::*;
pub use module::Configuration;
pub use owner::{Answer, Draft, Notice, Owner, Unusable, Word};
pub use prices::Prices;
pub use reader::{
    Compile, LoadError, POLL_INTERVAL, Reader, Rulebook, STALE_AFTER, Snapshot, Stored,
};
pub use released::{Bound, Ceiling, Unreleased, Wanted};

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "config"
);
kit_events::published!(ConfigEvent: source = "configuration", module = crate::Storage, subscribers = [
    "messages" => ["config.priceChangeScheduled.v1"],
]);

use kit_db::Migration;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        100,
        "0100_configuration",
        include_str!("../../../migrations/0100_configuration.sql"),
    ),
    Migration::new(
        101,
        "0101_configuration_record",
        include_str!("../../../migrations/0101_configuration_record.sql"),
    ),
    Migration::new(
        102,
        "0102_configuration_release",
        include_str!("../../../migrations/0102_configuration_release.sql"),
    ),
    Migration::new(
        103,
        "0103_configuration_signatures",
        include_str!("../../../migrations/0103_configuration_signatures.sql"),
    ),
    Migration::new(
        104,
        "0104_configuration_transfer",
        include_str!("../../../migrations/0104_configuration_transfer.sql"),
    ),
    Migration::new(
        105,
        "0105_configuration_institution",
        include_str!("../../../migrations/0105_configuration_institution.sql"),
    ),
    Migration::new(
        106,
        "0106_configuration_evidence",
        include_str!("../../../migrations/0106_configuration_evidence.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[&[kit_db::Checked]] = &[
    queries::ALL,
    queries::LIFE,
    queries::ACTIVATION,
    queries::SIGNING,
    queries::SWITCH,
    queries::ATTEST,
    queries::TRANSFER,
    queries::INSTITUTION,
];

use kit_contract::Code;
use kit_errors::codes::configuration::Configuration as Codes;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the configuration refuses. Nothing is stored when it does.
    pub enum ConfigError(Codes) {
        /// Schema, reference or translation fault, at this path.
        DocumentInvalid { path: Code } = DOCUMENT_INVALID, InvalidArgument, No;
        /// A value is less strict than that of a higher level.
        BoundViolated { value: Code, bound: Code } = BOUND_VIOLATED, FailedPrecondition, No;
        /// Legal values without verification are used in `live`.
        ValueUnverified { keys: Vec<Code> } = VALUE_UNVERIFIED, FailedPrecondition, No;
        /// The state does not allow the action.
        VersionState = VERSION_STATE, FailedPrecondition, No;
        /// The draft is based on a replaced version.
        BaseOutdated { differences: Vec<Code> } = BASE_OUTDATED, FailedPrecondition, NewIntention;
        /// Another version of this document is scheduled.
        AlreadyScheduled = ALREADY_SCHEDULED, FailedPrecondition, NewIntention;
        /// The package of a promotion is refused.
        PackageInvalid = PACKAGE_INVALID, InvalidArgument, No;
        /// Items of the checklist are not passed.
        ChecklistIncomplete { items: Vec<Code> } = CHECKLIST_INCOMPLETE, FailedPrecondition, NewIntention;
        /// The institution cannot move to this state.
        InstitutionState = INSTITUTION_STATE, FailedPrecondition, No;
        /// The function is off while the institution is suspended or closing.
        FunctionSuspended = FUNCTION_SUSPENDED, FailedPrecondition, NewIntention;
        /// A needed feature or provider is missing.
        FeatureDependency { missing: Vec<Code> } = FEATURE_DEPENDENCY, FailedPrecondition, NewIntention;
        /// A document holds a secret. The value is neither stored nor repeated.
        SecretInDocument = SECRET_IN_DOCUMENT, InvalidArgument, No;
        /// The app is older than the minimum.
        AppUpdateRequired = APP_UPDATE_REQUIRED, FailedPrecondition, NewIntention;
        /// Assets of the brand are missing or wrong for the build.
        BrandIncomplete { faults: Vec<Code> } = BRAND_INCOMPLETE, FailedPrecondition, No;
        /// The code of the institution is used already.
        InstitutionExists = INSTITUTION_EXISTS, AlreadyExists, No;
        /// No schema has this key.
        UnknownKey = UNKNOWN_KEY, InvalidArgument, No;
        /// A release does not carry the signatures, digest or number that it needs.
        ReleaseNotSigned = RELEASE_NOT_SIGNED, FailedPrecondition, No;
        /// The institution does not serve this place.
        PlaceNotServed = PLACE_NOT_SERVED, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`ConfigApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};
    use kit_errors::codes::configuration::Configuration;

    use crate::{CASES, ConfigError, OPERATIONS};

    /// Codes that owner modules, the request layer, the build, the set-up of a cell and the
    /// parts give, and no operation of the table.
    const ELSEWHERE: &[Configuration] = &[
        Configuration::FUNCTION_SUSPENDED,
        Configuration::APP_UPDATE_REQUIRED,
        Configuration::BRAND_INCOMPLETE,
        Configuration::INSTITUTION_EXISTS,
        Configuration::RELEASE_NOT_SIGNED,
        Configuration::PLACE_NOT_SERVED,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE.iter().map(|code| code.code()).collect();
        run_all::<_, ConfigError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
