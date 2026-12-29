// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in, phones, sessions, confirmations, payer codes and recovery.
//!
//! Other modules see [`IdentityApi`], its types and [`IdentityError`]. Trait, types and the
//! table of operations are generated from `docs/modules/identity.md` and
//! `proto/wallet/v1/identity.proto`.

mod access;
mod advance;
mod api;
mod approval;
mod code_owner;
mod codes;
mod complete;
mod completion;
mod confirm;
mod confirmers;
mod contract;
mod decide;
mod devices;
mod enrolment;
mod errors;
mod evidence;
mod external;
mod factors;
mod first_pin;
mod guardian;
mod held;
mod history;
mod id_token;
mod interface;
mod jobs;
mod kept;
mod keys;
mod limits;
mod manage;
mod module;
mod newphone;
mod noted;
mod once;
mod pace;
mod passkey;
mod payer;
mod phonenumber;
mod pinchange;
mod presence;
mod proof;
mod queries;
mod recovery;
mod recovery_jobs;
mod recovery_view;
mod redeem;
mod risk;
mod roles;
mod secrets;
mod session;
mod sets;
mod sign_in;
mod signed_lists;
mod stops;
mod switch;
mod tell;
mod ussd;
mod ussd_approval;
mod verify;
mod web;
mod web_session;
mod webauthn;

pub use enrolment::KeyEnrolment;
pub use errors::IdentityError;
pub use factors::{Forbidden, WAYS, check_factors};
pub use id_token::{Bank, BankKey, BankPublic};
pub use interface::*;
pub use module::{
    Browser, Declaration, Gateway, Outside, Settings, SignIn, Sim, TokenClaims, Trust, Web,
};
pub use risk::{RiskFallback, RiskFallbacks, RiskMoment, RiskQuestion};
pub use secrets::{Secrets, to_base64};
pub use signed_lists::{Sign, add_token_key, end_token_key, lists_from, publish_list};
pub use stops::{ServiceLevel, StopState, Stopped};

use kit_db::Migration;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "identity"
);

macro_rules! migration {
    ($number:literal, $name:literal) => {
        Migration::new(
            $number,
            $name,
            include_str!(concat!("../../../migrations/", $name, ".sql")),
        )
    };
}

/// The migrations of the sign-in, after those of the kit.
pub const MIGRATIONS: &[Migration] = &[
    migration!(80, "0080_identity_access"),
    migration!(81, "0081_identity_sessions"),
    migration!(82, "0082_identity_renewal"),
    migration!(83, "0083_identity_phones"),
    migration!(84, "0084_identity_signals"),
    migration!(85, "0085_identity_persons"),
    migration!(86, "0086_identity_approvals"),
    migration!(87, "0087_identity_roles"),
    migration!(88, "0088_identity_codes"),
    migration!(89, "0089_identity_recovery"),
    migration!(380, "0380_identity_passkey_counter"),
    migration!(382, "0382_identity_code_view"),
    migration!(385, "0385_identity_signed_lists"),
    migration!(388, "0388_identity_signed_list"),
    migration!(387, "0387_identity_staff_evidence"),
    migration!(399, "0399_identity_guardian"),
    migration!(400, "0400_identity_protection"),
    migration!(401, "0401_identity_browser"),
    migration!(402, "0402_identity_held"),
    migration!(403, "0403_identity_token_rate"),
    migration!(404, "0404_identity_first_pin"),
    migration!(405, "0405_identity_external"),
];

/// Every query of the module, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// The checks that every implementation of [`IdentityApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, IdentityError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, IdentityError>(bench, OPERATIONS, CASES, &[]).await
    }
}
