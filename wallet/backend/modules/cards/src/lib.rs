// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cards.
//!
//! Other modules see [`CardApi`], its types and [`CardError`]. The operations stand in
//! `docs/modules/cards.md`.

mod activation;
mod authorise;
mod cash;
mod cash_due;
mod cash_machine;
mod checks;
mod clearing;
mod closing;
mod controls;
mod debts;
mod dispute_work;
mod disputes;
mod due;
mod foreign;
mod interface;
mod life;
mod module;
mod online;
mod policy;
pub mod ports;
mod queries;
mod reads;
mod recurring;
mod replace;
mod reports;
mod request;
mod reversal;
mod settings;
mod standin;
mod store;
mod text;
mod tokens;
mod topup;
mod uses;

pub use interface::*;
pub use module::{CardModule, Parts};
pub use topup::OutsideCard;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "cards"
);

use kit_db::Migration;
use kit_errors::codes::cards::Cards as Codes;
use kit_money::Money;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        240,
        "0240_cards",
        include_str!("../../../migrations/0240_cards.sql"),
    ),
    Migration::new(
        241,
        "0241_cards_holds",
        include_str!("../../../migrations/0241_cards_holds.sql"),
    ),
    Migration::new(
        242,
        "0242_cards_clearing",
        include_str!("../../../migrations/0242_cards_clearing.sql"),
    ),
    Migration::new(
        243,
        "0243_cards_online",
        include_str!("../../../migrations/0243_cards_online.sql"),
    ),
    Migration::new(
        244,
        "0244_cards_disputes",
        include_str!("../../../migrations/0244_cards_disputes.sql"),
    ),
    Migration::new(
        512,
        "0512_cards_cash",
        include_str!("../../../migrations/0512_cards_cash.sql"),
    ),
    Migration::new(
        516,
        "0516_cards_foreign",
        include_str!("../../../migrations/0516_cards_foreign.sql"),
    ),
    Migration::new(
        540,
        "0540_cards_final",
        include_str!("../../../migrations/0540_cards_final.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum CardError(Codes) {
        /// The state does not allow the action.
        CardState = CARD_STATE, FailedPrecondition, No;
        /// Too many live cards.
        CardCount = CARD_COUNT, FailedPrecondition, No;
        /// Product, level or funding does not allow it.
        CardNotOffered = CARD_NOT_OFFERED, FailedPrecondition, No;
        /// Name not one of the permitted forms.
        NameOnCard = NAME_ON_CARD, FailedPrecondition, No;
        /// Address not verified or branch unknown.
        DeliveryPlace = DELIVERY_PLACE, FailedPrecondition, No;
        /// Digits or card read do not match.
        ActivationFailed { attempts_left: u32 } = ACTIVATION_FAILED, FailedPrecondition, NewIntention;
        /// Too many failures.
        ActivationLocked = ACTIVATION_LOCKED, FailedPrecondition, No;
        /// Freeze lifted on a blocked card.
        CardBlocked = CARD_BLOCKED, FailedPrecondition, No;
        /// No confirmation from the processor.
        ProcessorUnavailable = PROCESSOR_UNAVAILABLE, FailedPrecondition, NewIntention;
        /// Secure session used or expired.
        SessionEnded = SESSION_ENDED, FailedPrecondition, NewIntention;
        /// Limit above the maximum.
        CardLimitMax { maximum: Money } = CARD_LIMIT_MAX, FailedPrecondition, No;
        /// A switch-on is waiting.
        SwitchOnWaiting = SWITCH_ON_WAITING, FailedPrecondition, No;
        /// Online approval expired or answered.
        ApprovalClosed = APPROVAL_CLOSED, FailedPrecondition, No;
        /// Too late or payment not completed.
        DisputeNotAllowed = DISPUTE_NOT_ALLOWED, FailedPrecondition, No;
        /// A dispute is open.
        DisputeExists = DISPUTE_EXISTS, FailedPrecondition, No;
        /// File type, size or count not accepted.
        EvidenceInvalid = EVIDENCE_INVALID, FailedPrecondition, No;
        /// Card or phone cannot take the token.
        WalletProvisioning = WALLET_PROVISIONING, FailedPrecondition, No;
        /// Name mismatch or card refused.
        OutsideCardRefused = OUTSIDE_CARD_REFUSED, FailedPrecondition, No;
        /// A top-up limit would be exceeded.
        TopupLimit = TOPUP_LIMIT, FailedPrecondition, No;
        /// A new card or widening while a debt is open.
        CardDebt = CARD_DEBT, FailedPrecondition, No;
        /// A child widens a control.
        GuardianOnly = GUARDIAN_ONLY, FailedPrecondition, No;
        /// Cash with a code is switched off.
        CashNotOffered = CASH_NOT_OFFERED, FailedPrecondition, No;
        /// The amount is no multiple of the smallest note.
        CashAmount { step: Money } = CASH_AMOUNT, FailedPrecondition, No;
        /// The order does not allow this any more, or another one is open.
        CashOrderClosed = CASH_ORDER_CLOSED, FailedPrecondition, No;
        /// The money is not reserved yet.
        CashNotReserved = CASH_NOT_RESERVED, FailedPrecondition, NewIntention;
    }
}

/// The checks that every implementation of [`CardApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, CardError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, CardError>(bench, OPERATIONS, CASES, &[]).await
    }
}
