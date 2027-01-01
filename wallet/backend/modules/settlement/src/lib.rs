// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Settlement.
//!
//! Other modules see [`SettlementApi`], its types and [`SettlementError`]. The operations stand in
//! `docs/modules/settlement.md`.

mod admin;
mod api;
mod calc;
mod carried;
mod change;
mod close;
mod compare;
mod contradicted;
mod crash;
mod crossed;
mod delay;
mod end;
mod fault;
pub mod forms;
mod interface;
mod module;
mod orders;
mod payout;
mod ports;
mod positions;
mod queries;
mod reserve;
mod sides;
mod store;
mod work;

pub use admin::{Agreement, Refused, Resumed};
pub use contradicted::Contradicted;
pub use crossed::{Crossed, CrossedState, crossed};
pub use interface::*;
pub use module::SettlementModule;
pub use ports::*;
pub use sides::*;

use kit_db::Migration;
use kit_errors::codes::settlement::Settlement as Codes;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "settlement"
);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        170,
        "0170_settlement",
        include_str!("../../../migrations/0170_settlement.sql"),
    ),
    Migration::new(
        171,
        "0171_settlement_account_end",
        include_str!("../../../migrations/0171_settlement_account_end.sql"),
    ),
    Migration::new(
        172,
        "0172_settlement_statements",
        include_str!("../../../migrations/0172_settlement_statements.sql"),
    ),
    Migration::new(
        173,
        "0173_settlement_receiving",
        include_str!("../../../migrations/0173_settlement_receiving.sql"),
    ),
    Migration::new(
        174,
        "0174_settlement_comparison",
        include_str!("../../../migrations/0174_settlement_comparison.sql"),
    ),
    Migration::new(
        175,
        "0175_settlement_run",
        include_str!("../../../migrations/0175_settlement_run.sql"),
    ),
    Migration::new(
        176,
        "0176_settlement_orders",
        include_str!("../../../migrations/0176_settlement_orders.sql"),
    ),
    Migration::new(
        177,
        "0177_settlement_reading",
        include_str!("../../../migrations/0177_settlement_reading.sql"),
    ),
    Migration::new(
        452,
        "0452_settlement_contradiction",
        include_str!("../../../migrations/0452_settlement_contradiction.sql"),
    ),
    Migration::new(
        500,
        "0500_settlement_engine",
        include_str!("../../../migrations/0500_settlement_engine.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum SettlementError(Codes) {
        /// The state of the batch does not allow the action.
        BatchState = BATCH_STATE, FailedPrecondition, No;
        /// The amount is zero or below the minimum.
        NothingToPay = NOTHING_TO_PAY, FailedPrecondition, No;
        /// No account is active.
        PayoutAccountMissing = PAYOUT_ACCOUNT_MISSING, FailedPrecondition, No;
        /// The account is new.
        PayoutAccountWaiting = PAYOUT_ACCOUNT_WAITING, FailedPrecondition, No;
        /// Not agreed, timing `delayed`, or the number for the day is used up.
        InstantNotOffered { next_payout: kit_ids::Instant } =
            instant_not_offered(next_payout), FailedPrecondition, No;
        /// People must decide first.
        BatchHeld { next_payout: kit_ids::Instant } =
            batch_held(next_payout), FailedPrecondition, No;
        /// A document failed a check.
        AgreementInvalid = AGREEMENT_INVALID, FailedPrecondition, No;
        /// Number or opening balance does not follow.
        StatementGap = STATEMENT_GAP, FailedPrecondition, No;
        /// A statement by hand without two signatures.
        StatementNotSigned = STATEMENT_NOT_SIGNED, FailedPrecondition, No;
        /// §15.2 does not allow it for this kind.
        ResolutionNotAllowed = RESOLUTION_NOT_ALLOWED, FailedPrecondition, No;
        /// No evidence from the outside system.
        EvidenceMissing = EVIDENCE_MISSING, FailedPrecondition, No;
        /// Somebody else or a later statement was first.
        ExceptionDecided = EXCEPTION_DECIDED, FailedPrecondition, No;
        /// The exposure has reached the cap.
        CounterpartyCutOff = COUNTERPARTY_CUT_OFF, FailedPrecondition, No;
        /// More than the own money that the proof shows.
        OwnMoneyExceeded = OWN_MONEY_EXCEEDED, FailedPrecondition, No;
        /// A payment to an account outside the register.
        DestinationNotRegistered = DESTINATION_NOT_REGISTERED, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`SettlementApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use kit_contract::ContractError;

    use crate::{CASES, OPERATIONS, SettlementError};

    const LEFT_OUT: &str = "EndPayoutAccount";

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        // No operation gives these: a document that fails is refused when it is taken over,
        // and a counterparty that is cut off is refused by `movement`.
        checks(bench, &["1256", "1262"], |name| name != LEFT_OUT).await
    }

    /// The checks of the named operations only, for an implementation that has built no
    /// other; `elsewhere` are the last digits of the errors that only the others give.
    pub async fn run_only(bench: &impl Bench, built: &[&str], elsewhere: &[&str]) -> Vec<String> {
        checks(bench, elsewhere, |name| built.contains(&name)).await
    }

    async fn checks(
        bench: &impl Bench,
        elsewhere: &[&str],
        wanted: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let elsewhere: Vec<_> = <SettlementError as ContractError>::codes()
            .into_iter()
            .filter(|code| elsewhere.iter().any(|end| code.to_string().ends_with(end)))
            .collect();
        // `EndPayoutAccount` is left out: it needs an account of the person of the pass, which
        // the shared cases do not set up. `tests/server/end.rs` covers it.
        let table: Vec<_> = OPERATIONS
            .iter()
            .filter(|o| wanted(o.name))
            .copied()
            .collect();
        let cases: Vec<serde_json::Value> = serde_json::from_str(CASES).unwrap_or_default();
        let cases: Vec<_> = cases
            .into_iter()
            .filter(|case| case["operation"].as_str().is_some_and(&wanted))
            .collect();
        let cases = serde_json::Value::Array(cases).to_string();
        run_all::<_, SettlementError>(bench, table.leak(), &cases, &elsewhere).await
    }
}
