// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every instruction that moves money, from the quote to the final state.
//!
//! Other modules see `MovementApi`, its types and [`MovementError`]. Trait, types and the table
//! of operations are generated from `docs/modules/movement.md` and
//! `proto/wallet/v1/movement.proto`.

mod interface;

pub use interface::*;

use kit_contract::Code;
use kit_errors::codes::movement::Movement as Codes;
use kit_ids::{Instant, MovementReference};
use kit_money::Money;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the engine refuses. No money has moved when it does. An outcome that is unknown is no
    /// refusal: the movement is answered with the state `pending` and the outcome `unknown`.
    ///
    /// Every code has the class 422, except `DUPLICATE_SUSPECTED` 409, `NETWORK_UNAVAILABLE` 503,
    /// `ILLEGAL_TRANSITION` and `DEFINITION_INVALID` 500. The advice is `new_intention` for
    /// `QUOTE_EXPIRED`, `NETWORK_UNAVAILABLE`, `APPROVAL_INVALID` and `PERMIT_REFUSED`, because a
    /// new quote is needed, and `no` for all others; the document names no route as next step.
    pub enum MovementError(Codes) {
        /// The type is switched off for this role, channel or endpoint.
        TypeNotAvailable = TYPE_NOT_AVAILABLE;
        /// The quote is too old, used, or of someone else.
        QuoteExpired = QUOTE_EXPIRED;
        /// Source and destination are the same.
        SameEndpoint = SAME_ENDPOINT;
        /// The source is blocked, closed or not allowed.
        SourceNotUsable = SOURCE_NOT_USABLE;
        /// The receiver cannot receive this payment.
        DestinationNotUsable = DESTINATION_NOT_USABLE;
        /// The same payment was made a short time ago, and nobody has confirmed the second one.
        DuplicateSuspected { submitted_at: Instant } = DUPLICATE_SUSPECTED;
        /// It was already sent, or is final.
        NotCancellable { recall_offered: bool } = NOT_CANCELLABLE;
        /// A change of state that does not exist. A fault of the program.
        IllegalTransition = ILLEGAL_TRANSITION;
        /// Risk or screening refused. The reason is never told.
        RefusedForSafety { reference: Option<MovementReference> } = REFUSED_FOR_SAFETY;
        /// The external system refused.
        NetworkRefused { network_reason: Code } = NETWORK_REFUSED;
        /// No route is available, or the time for sending has passed. Nothing was sent.
        NetworkUnavailable = NETWORK_UNAVAILABLE;
        /// Wrong person, device, method or content, or used before.
        ApprovalInvalid = APPROVAL_INVALID;
        /// Type or time does not allow it, or the receiver has only a part of the money left.
        NotReversible { possible: Option<Money> } = NOT_REVERSIBLE;
        /// Below the minimum or above the maximum of the type.
        AmountOutOfRange { minimum: Money, maximum: Money } = AMOUNT_OUT_OF_RANGE;
        /// More than the rest of the original.
        RefundExceedsPayment { largest: Money } = REFUND_EXCEEDS_PAYMENT;
        /// A definition does not balance for these amounts, or failed another check.
        DefinitionInvalid { amounts: Vec<Code> } = DEFINITION_INVALID;
        /// The guard did not permit the payment to leave. Without a reference if nothing is booked.
        PermitRefused { reference: Option<MovementReference> } = PERMIT_REFUSED;
        /// The mandate has ended, belongs to another module, or the execution does not fit it.
        MandateNotValid = MANDATE_NOT_VALID;
        /// There is no proof from the external system.
        EvidenceMissing = EVIDENCE_MISSING;
    }
}

/// The checks that every implementation of `MovementApi` passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};
    use kit_errors::codes::movement::Movement as Codes;

    use crate::{CASES, MovementError, OPERATIONS};

    /// A fault of the program, a refusal that arrives later as the reason of a failed movement,
    /// and the check of a definition. No operation of the table gives them.
    const ELSEWHERE: &[Codes] = &[
        Codes::ILLEGAL_TRANSITION,
        Codes::NETWORK_REFUSED,
        Codes::DEFINITION_INVALID,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE.iter().map(|code| (*code).into()).collect();
        run_all::<_, MovementError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
