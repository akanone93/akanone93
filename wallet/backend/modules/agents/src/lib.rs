// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Agents.
//!
//! Other modules see [`AgentApi`], its types and [`AgentError`]. The operations stand in
//! `docs/modules/agents.md`.

mod advance;
mod application;
mod assisted;
mod cash;
mod cash_out;
mod change;
mod closure;
mod commission;
mod core;
mod errands;
mod fault;
mod finder;
mod float;
pub mod forms;
mod interface;
mod lists;
mod menu;
mod module;
mod notices;
mod onboarding;
mod once;
mod outlets;
mod payout;
mod place;
mod ports;
mod queries;
mod rebalance;
mod registration;
mod served;
mod shifts;
mod status;
mod supervision;
mod termination;
mod uses;
mod values;

pub use interface::*;
pub use menu::RecentService;
pub use module::AgentModule;
pub use ports::{
    Answer, Application, Balance, Counter, Course, Credit, Customer, CustomerBy, Look, Notice,
    Outside, PayOut, PayOutcome, Purpose, Quote, QuoteAsk, Relation, Service, Unanswered,
};
pub use values::{Class, Narrowing, Supervision, Values};

kit_db::module!(
    /// The module of this crate.
    pub Storage = "agents"
);

use kit_db::Migration;
use kit_errors::codes::agents::Agents as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        220,
        "0220_agents",
        include_str!("../../../migrations/0220_agents.sql"),
    ),
    Migration::new(
        223,
        "0223_agents_shifts",
        include_str!("../../../migrations/0223_agents_shifts.sql"),
    ),
    Migration::new(
        224,
        "0224_agents_cash_in",
        include_str!("../../../migrations/0224_agents_cash_in.sql"),
    ),
    Migration::new(
        225,
        "0225_agents_cash_out",
        include_str!("../../../migrations/0225_agents_cash_out.sql"),
    ),
    Migration::new(
        226,
        "0226_agents_commission",
        include_str!("../../../migrations/0226_agents_commission.sql"),
    ),
    Migration::new(
        227,
        "0227_agents_rebalance",
        include_str!("../../../migrations/0227_agents_rebalance.sql"),
    ),
    Migration::new(
        228,
        "0228_agents_expiry",
        include_str!("../../../migrations/0228_agents_expiry.sql"),
    ),
    Migration::new(
        229,
        "0229_agents_assisted",
        include_str!("../../../migrations/0229_agents_assisted.sql"),
    ),
    Migration::new(
        406,
        "0406_agents_finder",
        include_str!("../../../migrations/0406_agents_finder.sql"),
    ),
    Migration::new(
        407,
        "0407_agents_supervision",
        include_str!("../../../migrations/0407_agents_supervision.sql"),
    ),
    Migration::new(
        408,
        "0408_agents_ending",
        include_str!("../../../migrations/0408_agents_ending.sql"),
    ),
    Migration::new(
        409,
        "0409_agents_menu",
        include_str!("../../../migrations/0409_agents_menu.sql"),
    ),
    Migration::new(
        515,
        "0515_agents_counter_services",
        include_str!("../../../migrations/0515_agents_counter_services.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum AgentError(Codes) {
        /// Second record, or bound to another institution.
        AgentAlreadyBound = AGENT_ALREADY_BOUND, AlreadyExists, No;
        /// A check, visit or contract is missing.
        ApprovalIncomplete = APPROVAL_INCOMPLETE, FailedPrecondition, No;
        /// Test not passed or out of date.
        TrainingRequired = TRAINING_REQUIRED, FailedPrecondition, No;
        /// Device not bound to the outlet.
        DeviceNotBound = DEVICE_NOT_BOUND, FailedPrecondition, No;
        /// Too far from the outlet or outside the area.
        OutsidePremises = OUTSIDE_PREMISES, FailedPrecondition, NewIntention;
        /// Old, inaccurate, absent or simulated.
        LocationNotUsable = LOCATION_NOT_USABLE, FailedPrecondition, NewIntention;
        /// Float does not cover the service.
        FloatTooLow = FLOAT_TOO_LOW, FailedPrecondition, NewIntention;
        /// Another helper accepted.
        RequestTaken = REQUEST_TAKEN, FailedPrecondition, No;
        /// No usable wallet.
        CustomerCannotReceive = CUSTOMER_CANNOT_RECEIVE, FailedPrecondition, No;
        /// Customer refuses deposits by others.
        DepositByOthersOff = DEPOSIT_BY_OTHERS_OFF, FailedPrecondition, No;
        /// Deposit to the actor's own wallet.
        SelfDealing = SELF_DEALING, FailedPrecondition, No;
        /// Movement not completed.
        CashNotDue = CASH_NOT_DUE, FailedPrecondition, No;
        /// Right, limit or hour of an assistant.
        AssistantLimit = ASSISTANT_LIMIT, FailedPrecondition, No;
        /// No open shift, or one already open elsewhere.
        ShiftRequired = SHIFT_REQUIRED, FailedPrecondition, No;
        /// No active outlet with this number.
        OutletUnknown = OUTLET_UNKNOWN, NotFound, No;
        /// Replaced sticker.
        OutletCodeVoid = OUTLET_CODE_VOID, FailedPrecondition, No;
        /// Suspended, paused, closed.
        OutletNotAvailable = OUTLET_NOT_AVAILABLE, FailedPrecondition, No;
        /// Service not allowed for the class or outlet.
        ServiceNotInClass = SERVICE_NOT_IN_CLASS, FailedPrecondition, No;
        /// Too many open requests.
        RebalanceLimit = REBALANCE_LIMIT, FailedPrecondition, No;
        /// The amount is no multiple of the smallest amount in cash.
        NotPayableInCash { smaller: kit_money::Money, larger: kit_money::Money } =
            NOT_PAYABLE_IN_CASH, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`AgentApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{AgentError, CASES, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, AgentError>(bench, OPERATIONS, CASES, &[]).await
    }
}
