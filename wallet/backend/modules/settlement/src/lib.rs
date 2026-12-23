// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Settlement with merchants, agents, billers, partners and networks: batches, payout
//! accounts, positions, statements from outside, their comparison and the exceptions.
//!
//! Other modules see [`SettlementApi`], its types and [`SettlementError`]. Trait, types and the
//! table of operations are generated from `docs/modules/settlement.md` and
//! `proto/wallet/v1/settlement.proto`.

mod interface;

pub use interface::*;

use kit_contract::Code;
use kit_errors::codes::settlement::Settlement;
use kit_ids::{BusinessDate, Instant};
use kit_money::Money;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why settlement refuses. Nothing is paid or booked when it does. A payout whose outcome is
    /// unknown is no refusal: its batch stays `paying`.
    ///
    /// Every code has the class 422, `EXCEPTION_DECIDED` 409. The advice is `no` for all; the
    /// document names no route as next step.
    pub enum SettlementError(Settlement) {
        /// The state of the batch does not allow the action.
        BatchState = BATCH_STATE;
        /// The amount is zero or below the minimum.
        NothingToPay { amount: Money, next_on: BusinessDate } = NOTHING_TO_PAY;
        /// No payout account is active. The merchant wallet can be used.
        PayoutAccountMissing = PAYOUT_ACCOUNT_MISSING;
        /// The payout account is new. The merchant wallet can be used at once.
        PayoutAccountWaiting { usable_from: Instant } = PAYOUT_ACCOUNT_WAITING;
        /// A payout at once is not agreed, or its number for the day is used up.
        InstantNotOffered { next_on: BusinessDate } = INSTANT_NOT_OFFERED;
        /// People must decide first.
        BatchHeld { answer_on: BusinessDate, next_on: BusinessDate } = BATCH_HELD;
        /// A document of agreements failed a check at this entry.
        AgreementInvalid { entry: Code } = AGREEMENT_INVALID;
        /// Number or opening balance does not follow the statement before.
        StatementGap = STATEMENT_GAP;
        /// A statement by hand does not have two signatures.
        StatementNotSigned = STATEMENT_NOT_SIGNED;
        /// The kind of the exception does not allow this resolution.
        ResolutionNotAllowed = RESOLUTION_NOT_ALLOWED;
        /// The evidence from the outside system is missing.
        EvidenceMissing = EVIDENCE_MISSING;
        /// Somebody else or a later statement was first.
        ExceptionDecided = EXCEPTION_DECIDED;
        /// The exposure of the counterparty has reached its cap.
        CounterpartyCutOff = COUNTERPARTY_CUT_OFF;
        /// More than the own money that the proof shows, or the proof is not covered.
        OwnMoneyExceeded = OWN_MONEY_EXCEEDED;
        /// The account is not in the register of the guard. An alarm is raised.
        DestinationNotRegistered = DESTINATION_NOT_REGISTERED;
    }
}

/// The checks that every implementation of [`SettlementApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};
    use kit_errors::codes::settlement::Settlement;

    use crate::{CASES, OPERATIONS, SettlementError};

    /// Codes that the check of a document and new movements give, and no operation of the table.
    const ELSEWHERE: &[Settlement] = &[
        Settlement::AGREEMENT_INVALID,
        Settlement::COUNTERPARTY_CUT_OFF,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE.iter().map(|code| (*code).into()).collect();
        run_all::<_, SettlementError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
