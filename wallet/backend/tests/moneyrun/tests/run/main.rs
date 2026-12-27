// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Random runs against the real engine (testing.md §5).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    dead_code,
    reason = "tests may stop"
)]

#[path = "../../../../modules/movement/tests/server/canonical.rs"]
mod canonical;
mod check;
mod exec;
mod generate;
#[path = "../../../../modules/movement/tests/server/outside.rs"]
mod outside;
mod runs;
mod world;

/// The PIN service is not part of these runs; `outside` names this check.
mod pins {
    use kit_contract::Refused;
    use kit_errors::GeneralError;
    use movement::SealedPin;

    pub(crate) async fn check(
        _: &crate::outside::Outside,
        _: SealedPin<'_>,
    ) -> Result<(), Refused> {
        Err(GeneralError::FeatureDisabled.into())
    }
}
