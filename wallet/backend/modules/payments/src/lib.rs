// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments.
//!
//! Other modules see [`PaymentApi`], its types and [`PaymentError`]. The operations stand in
//! `docs/modules/payments.md`.

mod airtime;
mod autoclose;
mod autopay;
mod autorun;
mod autosend;
mod biller;
mod catalogue;
mod check;
mod debitrun;
mod debits;
mod fault;
mod fields;
mod history;
mod interface;
mod mandate_ports;
mod module;
mod once;
mod outcome;
mod outlet;
mod pay;
mod ports;
mod program;
mod programrun;
mod queries;
mod records;
mod remind;
mod results;
mod saved;
mod seal;
mod shop;
mod text;
mod tokens;
mod uses;

pub use autoclose::PaymentObligation;
pub use catalogue::check_biller;
pub use debitrun::DebitAnnouncement;
pub use interface::*;
pub use module::PaymentModule;
pub use outcome::MovementSeen;
pub use ports::*;

use kit_contract::Code;
use kit_db::Migration;
use kit_errors::codes::payments::Payments as Codes;
use kit_money::Money;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "payment"
);
kit_events::published!(PaymentEvent: source = "payments", module = Storage, subscribers = [
    "messages" => [
        "payment.autoPayFailed.v1",
        "payment.autoPayUpcoming.v1",
        "payment.billDue.v1",
        "payment.programAsked.v1",
        "payment.programPaid.v1",
        "payment.programRefused.v1",
        "payment.tokenMissing.v1",
        "payment.tokenReady.v1",
    ],
    "support" => ["payment.tokenMissing.v1", "payment.tokenReady.v1"],
]);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        210,
        "0210_payments",
        include_str!("../../../migrations/0210_payments.sql"),
    ),
    Migration::new(
        211,
        "0211_payment_checks",
        include_str!("../../../migrations/0211_payment_checks.sql"),
    ),
    Migration::new(
        212,
        "0212_payment_purchases",
        include_str!("../../../migrations/0212_payment_purchases.sql"),
    ),
    Migration::new(
        213,
        "0213_payment_tokens",
        include_str!("../../../migrations/0213_payment_tokens.sql"),
    ),
    Migration::new(
        214,
        "0214_payment_saved",
        include_str!("../../../migrations/0214_payment_saved.sql"),
    ),
    Migration::new(
        215,
        "0215_payment_parties",
        include_str!("../../../migrations/0215_payment_parties.sql"),
    ),
    Migration::new(
        216,
        "0216_payment_auto",
        include_str!("../../../migrations/0216_payment_auto.sql"),
    ),
    Migration::new(
        217,
        "0217_payment_shops",
        include_str!("../../../migrations/0217_payment_shops.sql"),
    ),
    Migration::new(
        218,
        "0218_payment_channels",
        include_str!("../../../migrations/0218_payment_channels.sql"),
    ),
    Migration::new(
        219,
        "0219_payment_debits",
        include_str!("../../../migrations/0219_payment_debits.sql"),
    ),
    Migration::new(
        511,
        "0511_payment_program",
        include_str!("../../../migrations/0511_payment_program.sql"),
    ),
    Migration::new(
        518,
        "0518_payment_outlets",
        include_str!("../../../migrations/0518_payment_outlets.sql"),
    ),
    Migration::new(
        525,
        "0525_payment_stops",
        include_str!("../../../migrations/0525_payment_stops.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum PaymentError(Codes) {
        /// Stopped or unknown biller.
        BillerNotAvailable = BILLER_NOT_AVAILABLE, FailedPrecondition, No;
        /// Field rule broken.
        ReferenceFormat { field: Code } = REFERENCE_FORMAT, InvalidArgument, No;
        /// Biller does not know it.
        ReferenceUnknown = REFERENCE_UNKNOWN, FailedPrecondition, No;
        /// No open bill.
        NothingToPay = NOTHING_TO_PAY, FailedPrecondition, No;
        /// Check timed out.
        BillerNoAnswer = BILLER_NO_ANSWER, Unavailable, NewIntention;
        /// Result too old or of another party.
        BillCheckExpired = BILL_CHECK_EXPIRED, FailedPrecondition, NewIntention;
        /// Check limit reached.
        TooManyChecks = TOO_MANY_CHECKS, ResourceExhausted, NewIntention;
        /// Breaks the amount rule or the code.
        AmountNotAllowed { minimum: Option<Money>, maximum: Option<Money> } = AMOUNT_NOT_ALLOWED, FailedPrecondition, No;
        /// Same bill in progress.
        AlreadyBeingPaid = ALREADY_BEING_PAID, FailedPrecondition, No;
        /// Too many resends.
        ResendLimit = RESEND_LIMIT, ResourceExhausted, NewIntention;
        /// Not yet received.
        TokenNotReady = TOKEN_NOT_READY, FailedPrecondition, NewIntention;
        /// Name of shop or meter not confirmed.
        ConfirmationNeeded = CONFIRMATION_NEEDED, FailedPrecondition, No;
        /// Biller cannot read bills.
        AutopayNotPossible = AUTOPAY_NOT_POSSIBLE, FailedPrecondition, No;
        /// Missing approval or outside it.
        AutopayApprovalNeeded = AUTOPAY_APPROVAL_NEEDED, FailedPrecondition, No;
        /// Skip after submission.
        RunAlreadySent = RUN_ALREADY_SENT, FailedPrecondition, No;
        /// No operator for the number.
        OperatorNotFound = OPERATOR_NOT_FOUND, FailedPrecondition, No;
        /// Bundle withdrawn or price changed.
        ProductChanged { price: Option<Money> } = PRODUCT_CHANGED, FailedPrecondition, NewIntention;
        /// Other number not confirmed.
        IrreversibleConfirmation = IRREVERSIBLE_CONFIRMATION, FailedPrecondition, No;
        /// Code of a person.
        PersonalCode = PERSONAL_CODE, FailedPrecondition, No;
        /// Expired, paid, unknown or inactive.
        CodeNotPayable = CODE_NOT_PAYABLE, FailedPrecondition, No;
        /// Other scheme or web address.
        CodeNotSupported = CODE_NOT_SUPPORTED, FailedPrecondition, No;
        /// Not accepted or too high.
        TipNotAllowed = TIP_NOT_ALLOWED, FailedPrecondition, No;
        /// The period to take a debit back has passed, or it was given back already.
        DebitNotReclaimable = DEBIT_NOT_RECLAIMABLE, FailedPrecondition, No;
        /// The program may not pay this.
        ProgramNotAllowed = PROGRAM_NOT_ALLOWED, FailedPrecondition, No;
        /// Another payment of the program waits for the person.
        ProgramWaits = PROGRAM_WAITS, FailedPrecondition, NewIntention;
        /// Decided, or its time is over.
        ProgramPaymentClosed = PROGRAM_PAYMENT_CLOSED, FailedPrecondition, No;
        /// Too many programs, or terms that no program can have.
        ProgramTerms = PROGRAM_TERMS, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`PaymentApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::ContractError;
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, PaymentError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, PaymentError>(bench, OPERATIONS, CASES, &[]).await
    }

    /// The checks of the named operations only, for an implementation that has built no
    /// other; `elsewhere` are the last digits of the errors that only the others give.
    pub async fn run_only(bench: &impl Bench, built: &[&str], elsewhere: &[&str]) -> Vec<String> {
        let elsewhere: Vec<_> = <PaymentError as ContractError>::codes()
            .into_iter()
            .filter(|code| elsewhere.iter().any(|end| code.to_string().ends_with(end)))
            .collect();
        let table: Vec<_> = OPERATIONS
            .iter()
            .filter(|o| built.contains(&o.name))
            .copied()
            .collect();
        let cases: Vec<serde_json::Value> = serde_json::from_str(CASES).unwrap_or_default();
        let cases: Vec<_> = cases
            .into_iter()
            .filter(|case| {
                case["operation"]
                    .as_str()
                    .is_some_and(|name| built.contains(&name))
            })
            .collect();
        let cases = serde_json::Value::Array(cases).to_string();
        run_all::<_, PaymentError>(bench, table.leak(), &cases, &elsewhere).await
    }
}
