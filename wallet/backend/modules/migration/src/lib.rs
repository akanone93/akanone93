// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Migration and Launch.
//!
//! Other modules see [`MigrationApi`], its types and [`MigrationError`]. The operations stand in
//! `docs/modules/migration.md`.

mod accept;
mod apply;
mod check;
mod common;
mod decisions;
mod departure;
mod drive;
mod exceptions;
mod execute;
mod fault;
mod interface;
mod leaving;
mod matching;
mod mode;
mod module;
mod once;
mod ports;
mod queries;
mod rollback;
mod rollout;
mod runs;
mod sealing;
mod secrets;
mod sheet;
mod switch;
mod templates;
mod upload;
mod waves;

pub use departure::{Departure, ExportControl, ExportFile, Side, WalletBalance};
pub use drive::Driven;
pub use execute::Progress;
pub use interface::*;
pub use kit_contract::Refusal;
pub use leaving::{EXPORT_FILES, ExportRecord};
pub use module::MigrationModule;
pub use ports::{
    Candidate, Cohort, Desk, Environments, Figures, Launch, Limits, Member, Movement, NewSystem,
    Notice, Object, OldSystem, Opening, Owners, Person, PortError, Ports, Report, Settings,
    Standing, Work,
};
pub use sealing::{MANIFEST, open_export, verify_export};
pub use secrets::Keys;
pub use switch::Leading;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "migration"
);
kit_events::published!(MigrationEvent: source = "migration", module = crate::Storage, subscribers = [
    "messages" => [
        "migration.customerSwitched.v1",
        "migration.customerReturned.v1",
    ],
]);

use kit_db::Migration;
use kit_errors::codes::migration::Migration as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        350,
        "0350_migration",
        include_str!("../../../migrations/0350_migration.sql"),
    ),
    Migration::new(
        351,
        "0351_migration_guards",
        include_str!("../../../migrations/0351_migration_guards.sql"),
    ),
    Migration::new(
        352,
        "0352_migration_one_party",
        include_str!("../../../migrations/0352_migration_one_party.sql"),
    ),
    Migration::new(
        353,
        "0353_migration_sums_queue",
        include_str!("../../../migrations/0353_migration_sums_queue.sql"),
    ),
    Migration::new(
        354,
        "0354_migration_pause_rollback",
        include_str!("../../../migrations/0354_migration_pause_rollback.sql"),
    ),
    Migration::new(
        355,
        "0355_migration_switch",
        include_str!("../../../migrations/0355_migration_switch.sql"),
    ),
    Migration::new(
        356,
        "0356_migration_waves",
        include_str!("../../../migrations/0356_migration_waves.sql"),
    ),
    Migration::new(
        357,
        "0357_migration_switch_gate",
        include_str!("../../../migrations/0357_migration_switch_gate.sql"),
    ),
    Migration::new(
        358,
        "0358_migration_leaving",
        include_str!("../../../migrations/0358_migration_leaving.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum MigrationError(Codes) {
        /// Transition not allowed.
        RunState = RUN_STATE, FailedPrecondition, No;
        /// No matching trials.
        TrialMissing = TRIAL_MISSING, FailedPrecondition, No;
        /// Another run writes.
        RunAlreadyActive = RUN_ALREADY_ACTIVE, FailedPrecondition, No;
        /// Missing or double source key.
        ReferenceInvalid = REFERENCE_INVALID, FailedPrecondition, No;
        /// Same key with other content.
        SourceChanged = SOURCE_CHANGED, FailedPrecondition, No;
        /// Old code not in the table or expired.
        OldCodeUnknown = OLD_CODE_UNKNOWN, FailedPrecondition, No;
        /// A full card number in a file.
        CardDataRefused = CARD_DATA_REFUSED, FailedPrecondition, No;
        /// Control totals differ.
        BalanceMismatch = BALANCE_MISMATCH, FailedPrecondition, No;
        /// Run accepted or customers already moved money.
        RollbackNotPossible = ROLLBACK_NOT_POSSIBLE, FailedPrecondition, No;
        /// The switch did not finish.
        SwitchFailed = SWITCH_FAILED, FailedPrecondition, No;
        /// Period passed or old system cannot take the movements.
        WayBackNotPossible = WAY_BACK_NOT_POSSIBLE, FailedPrecondition, No;
        /// Time, figure or checklist not met.
        WaveNotReady = WAVE_NOT_READY, FailedPrecondition, No;
        /// Balances differ.
        ModeChangeDiffers = MODE_CHANGE_DIFFERS, FailedPrecondition, No;
        /// Retention or confirmation missing.
        DeletionNotAllowed = DELETION_NOT_ALLOWED, FailedPrecondition, No;
        /// Action for a customer whose leading system is the other one.
        SystemNotLeading = SYSTEM_NOT_LEADING, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`MigrationApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};
    use kit_errors::codes::migration::Migration;

    use crate::{CASES, MigrationError, OPERATIONS};

    /// Codes that no operation gives: a second run is refused where a run is started, by the
    /// job; the change of mode is no operation of the interface; the other two stand in the
    /// lines of the error file.
    const ELSEWHERE: [Migration; 4] = [
        Migration::MODE_CHANGE_DIFFERS,
        Migration::RUN_ALREADY_ACTIVE,
        Migration::REFERENCE_INVALID,
        Migration::SOURCE_CHANGED,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE.iter().map(|code| code.code()).collect();
        run_all::<_, MigrationError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
