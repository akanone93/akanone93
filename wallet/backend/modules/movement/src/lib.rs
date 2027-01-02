// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every instruction that moves money, from the quote to the final state.
//!
//! Other modules see `MovementApi`, its types and [`MovementError`]. Trait, types and the table
//! of operations are generated from `docs/modules/movement.md` and
//! `proto/wallet/v1/movement.proto`.

mod accounted;
mod api;
mod approval;
mod arriving;
mod asked;
mod booking;
mod booking_calls;
mod cancel;
mod claim_ends;
mod claims;
mod closure;
mod company;
mod container;
mod container_read;
mod container_run;
mod containers;
mod content;
mod counter;
mod debit;
mod definition_check;
pub mod definitions;
pub mod designed;
mod ends;
mod engine;
mod events_out;
mod examples;
mod exchange;
mod expected;
mod facts;
mod goal;
mod governance;
mod help;
mod holders;
mod interface;
mod journal;
mod mandate;
mod open_outcomes;
mod outbound;
mod owed;
mod owed_booking;
mod payee;
mod persons;
mod ports;
mod price;
mod process;
mod program;
mod queries;
mod quote;
mod quote_answer;
mod reads;
mod reason;
mod receiving;
mod recovery;
mod refusals;
mod reports;
mod returns;
mod reversal;
mod sending;
mod services;
mod shop;
mod state;
mod stored;
mod submit;
mod taxes;
mod timing;

pub use accounted::Open;
pub use claims::Claims;
pub use ends::{EndedNote, Ends, EndsPage, Gone, NoAnswer};
pub use engine::{Engine, Fault, Parts};
pub use governance::{ApprovalRule, Barred};
pub use help::{Help, Helpers, Helping};
pub use interface::*;
pub use open_outcomes::{Contradiction, Exceptions, Unknown};
pub use outbound::{
    Answer, Class, Departure, Gate, Network, Outbound, Payee, Payees, Permission, Request, Route,
    Ruling, SendRules, Silence,
};
pub use owed::Stated;
pub use ports::{
    Asks, COMPANY, COMPANY_ALONE, Configuration, Confirmer, Confirmers, Directory, ExchangeRules,
    MandateGuard, PinCheck, Rules, Screened, Screening, SealedPin, ServiceRules, WalletFacts,
};
pub use recovery::{RESUME_AFTER, RESUME_PAUSE};
pub use services::{Asked, Service, ServiceHandle};
pub use shop::{Merchant, MerchantAccount, Merchants};
pub use timing::ExecutionDay;

use kit_contract::Code;
use kit_errors::codes::movement::Movement as Codes;
use kit_ids::{Instant, MovementReference};
use kit_money::Money;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "movement"
);

/// The migrations of the module.
pub const MIGRATIONS: &[kit_db::Migration] = &[
    kit_db::Migration::new(
        70,
        "0070_movement",
        include_str!("../../../migrations/0070_movement.sql"),
    ),
    kit_db::Migration::new(
        71,
        "0071_movement_functions",
        include_str!("../../../migrations/0071_movement_functions.sql"),
    ),
    kit_db::Migration::new(
        72,
        "0072_movement_reads",
        include_str!("../../../migrations/0072_movement_reads.sql"),
    ),
    kit_db::Migration::new(
        73,
        "0073_movement_approval",
        include_str!("../../../migrations/0073_movement_approval.sql"),
    ),
    kit_db::Migration::new(
        74,
        "0074_movement_mandate",
        include_str!("../../../migrations/0074_movement_mandate.sql"),
    ),
    kit_db::Migration::new(
        75,
        "0075_movement_state",
        include_str!("../../../migrations/0075_movement_state.sql"),
    ),
    kit_db::Migration::new(
        76,
        "0076_movement_ends",
        include_str!("../../../migrations/0076_movement_ends.sql"),
    ),
    kit_db::Migration::new(
        77,
        "0077_movement_holders",
        include_str!("../../../migrations/0077_movement_holders.sql"),
    ),
    kit_db::Migration::new(
        78,
        "0078_movement_send",
        include_str!("../../../migrations/0078_movement_send.sql"),
    ),
    kit_db::Migration::new(
        79,
        "0079_movement_ends_and_services",
        include_str!("../../../migrations/0079_movement_ends_and_services.sql"),
    ),
    kit_db::Migration::new(
        230,
        "0230_movement_services",
        include_str!("../../../migrations/0230_movement_services.sql"),
    ),
    kit_db::Migration::new(
        231,
        "0231_movement_claims",
        include_str!("../../../migrations/0231_movement_claims.sql"),
    ),
    kit_db::Migration::new(
        232,
        "0232_movement_exchange",
        include_str!("../../../migrations/0232_movement_exchange.sql"),
    ),
    kit_db::Migration::new(
        233,
        "0233_movement_remit",
        include_str!("../../../migrations/0233_movement_remit.sql"),
    ),
    kit_db::Migration::new(
        234,
        "0234_movement_incoming",
        include_str!("../../../migrations/0234_movement_incoming.sql"),
    ),
    kit_db::Migration::new(
        235,
        "0235_movement_returns",
        include_str!("../../../migrations/0235_movement_returns.sql"),
    ),
    kit_db::Migration::new(
        236,
        "0236_movement_shops",
        include_str!("../../../migrations/0236_movement_shops.sql"),
    ),
    kit_db::Migration::new(
        237,
        "0237_movement_reversals",
        include_str!("../../../migrations/0237_movement_reversals.sql"),
    ),
    kit_db::Migration::new(
        238,
        "0238_movement_container",
        include_str!("../../../migrations/0238_movement_container.sql"),
    ),
    kit_db::Migration::new(
        239,
        "0239_movement_debits",
        include_str!("../../../migrations/0239_movement_debits.sql"),
    ),
    kit_db::Migration::new(
        450,
        "0450_movement_owed",
        include_str!("../../../migrations/0450_movement_owed.sql"),
    ),
    kit_db::Migration::new(
        451,
        "0451_movement_notice",
        include_str!("../../../migrations/0451_movement_notice.sql"),
    ),
    kit_db::Migration::new(
        453,
        "0453_movement_company",
        include_str!("../../../migrations/0453_movement_company.sql"),
    ),
    kit_db::Migration::new(
        454,
        "0454_movement_asked",
        include_str!("../../../migrations/0454_movement_asked.sql"),
    ),
    kit_db::Migration::new(
        455,
        "0455_movement_arriving",
        include_str!("../../../migrations/0455_movement_arriving.sql"),
    ),
    kit_db::Migration::new(
        501,
        "0501_movement_send_window",
        include_str!("../../../migrations/0501_movement_send_window.sql"),
    ),
    kit_db::Migration::new(
        504,
        "0504_movement_money_missing",
        include_str!("../../../migrations/0504_movement_money_missing.sql"),
    ),
    kit_db::Migration::new(
        509,
        "0509_movement_helper",
        include_str!("../../../migrations/0509_movement_helper.sql"),
    ),
    kit_db::Migration::new(
        510,
        "0510_movement_program",
        include_str!("../../../migrations/0510_movement_program.sql"),
    ),
    kit_db::Migration::new(
        513,
        "0513_movement_service_kinds",
        include_str!("../../../migrations/0513_movement_service_kinds.sql"),
    ),
    kit_db::Migration::new(
        514,
        "0514_movement_counter",
        include_str!("../../../migrations/0514_movement_counter.sql"),
    ),
    kit_db::Migration::new(
        519,
        "0519_reversal_claims",
        include_str!("../../../migrations/0519_reversal_claims.sql"),
    ),
];

pub use container::{ContainerLeaf, container_tree};
pub use receiving::{Arrival, ArrivalCase, Arrivals, Named};

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// The samples with which the engine passes the suite of a participant of a closure.
pub const CLOSURE_CASES: &str = include_str!("../closure.json");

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
        TypeNotAvailable = TYPE_NOT_AVAILABLE, FailedPrecondition, No;
        /// The quote is too old, used, or of someone else.
        QuoteExpired = QUOTE_EXPIRED, FailedPrecondition, NewIntention;
        /// Source and destination are the same.
        SameEndpoint = SAME_ENDPOINT, FailedPrecondition, No;
        /// The source is blocked, closed or not allowed.
        SourceNotUsable = SOURCE_NOT_USABLE, FailedPrecondition, No;
        /// The receiver cannot receive this payment.
        DestinationNotUsable = DESTINATION_NOT_USABLE, FailedPrecondition, No;
        /// The same payment was made a short time ago, and nobody has confirmed the second one.
        DuplicateSuspected { submitted_at: Instant } = DUPLICATE_SUSPECTED, AlreadyExists, No;
        /// It was already sent, or is final.
        NotCancellable { recall_offered: bool } = NOT_CANCELLABLE, FailedPrecondition, No;
        /// A change of state that does not exist. A fault of the program.
        IllegalTransition = ILLEGAL_TRANSITION, Internal, No;
        /// Risk or screening refused. The reason is never told.
        RefusedForSafety { reference: Option<MovementReference> } = REFUSED_FOR_SAFETY, FailedPrecondition, No;
        /// The external system refused.
        NetworkRefused { network_reason: Code } = NETWORK_REFUSED, FailedPrecondition, No;
        /// No route is available, or the time for sending has passed. Nothing was sent.
        NetworkUnavailable = NETWORK_UNAVAILABLE, Unavailable, NewIntention;
        /// Wrong person, device, method or content, or used before.
        ApprovalInvalid = APPROVAL_INVALID, FailedPrecondition, NewIntention;
        /// Type or time does not allow it, or the receiver has only a part of the money left.
        NotReversible { possible: Option<Money> } = NOT_REVERSIBLE, FailedPrecondition, No;
        /// Below the minimum or above the maximum of the type.
        AmountOutOfRange { minimum: Money, maximum: Money } = AMOUNT_OUT_OF_RANGE, FailedPrecondition, No;
        /// More than the rest of the original.
        RefundExceedsPayment { largest: Money } = REFUND_EXCEEDS_PAYMENT, FailedPrecondition, No;
        /// A definition does not balance for these amounts, or failed another check.
        DefinitionInvalid { amounts: Vec<Code> } = DEFINITION_INVALID, Internal, No;
        /// The guard did not permit the payment to leave. Without a reference if nothing is booked.
        PermitRefused { reference: Option<MovementReference> } = PERMIT_REFUSED, FailedPrecondition, NewIntention;
        /// The mandate has ended, belongs to another module, or the execution does not fit it.
        MandateNotValid = MANDATE_NOT_VALID, FailedPrecondition, No;
        /// The acting person may not pay this for the other one.
        NotForHelper = NOT_FOR_HELPER, FailedPrecondition, No;
        /// There is no proof from the external system.
        EvidenceMissing = EVIDENCE_MISSING, FailedPrecondition, No;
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
        let elsewhere: Vec<_> = ELSEWHERE
            .iter()
            .map(|code| kit_errors::Registered::from(*code).code())
            .collect();
        run_all::<_, MovementError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
