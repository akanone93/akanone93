// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Business Banking.
//!
//! Other modules see [`BusinessApi`], its types and [`BusinessError`]. The operations stand in
//! `docs/modules/business.md`.

mod access;
mod account;
mod billing;
mod billing_ports;
mod changes;
mod closing;
mod collections;
mod debit_csv;
mod debit_money;
mod debit_ports;
mod debit_run;
mod decide;
mod ended;
mod engine;
mod fault;
mod file_answer;
mod file_correct;
mod file_csv;
mod file_head;
mod file_ops;
mod file_ports;
mod file_reading;
mod file_run;
mod file_stop;
mod file_upload;
mod file_xml;
mod formats;
pub mod forms;
mod incoming;
mod interface;
mod invoices;
mod mandate_work;
mod mandates;
mod module;
mod notices;
mod once;
mod orders;
mod payment;
mod ports;
mod position;
mod queries;
mod reading;
mod record;
mod register;
mod release;
mod review;
mod rights;
mod rules;
mod seal;
mod sending;
mod server;
mod settings;
mod software;
mod software_api;
mod suppliers;
mod users;
mod ussd;
mod work;

pub use debit_ports::{
    AskedMandate, Charge, Collected, DebitOutcome, DebitTerms, Debits, PayerSays, UnjoinedDebits,
};
pub use debit_run::ConfirmedMandate;
pub use engine::{Engine, Facts, OutsideAccount, Quoted, Taken};
mod statements;
mod uses;

pub use billing_ports::{
    Authority, Billing, Entry, Incoming, Notice, Parcel, Statement, TaxRule, UnjoinedBilling,
};
pub use fault::Fault;
pub use file_ports::{
    Container, FileWork, Item, KnownLine, Payee, Price, RawLine, Scanned, UnjoinedFiles,
};
pub use interface::*;
pub use module::BusinessModule;
pub use ports::{Application, Denied, Others, Unavailable, Unjoined};
pub use seal::Secrets;
pub use settings::{FileSettings, ReminderPlan, Settings};
pub use software_api::SoftwareCall;

use kit_db::Migration;
use kit_errors::codes::business::Business as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        340,
        "0340_business",
        include_str!("../../../migrations/0340_business.sql"),
    ),
    Migration::new(
        341,
        "0341_business_functions",
        include_str!("../../../migrations/0341_business_functions.sql"),
    ),
    Migration::new(
        342,
        "0342_business_orders",
        include_str!("../../../migrations/0342_business_orders.sql"),
    ),
    Migration::new(
        343,
        "0343_business_order_functions",
        include_str!("../../../migrations/0343_business_order_functions.sql"),
    ),
    Migration::new(
        344,
        "0344_business_files",
        include_str!("../../../migrations/0344_business_files.sql"),
    ),
    Migration::new(
        345,
        "0345_business_file_functions",
        include_str!("../../../migrations/0345_business_file_functions.sql"),
    ),
    Migration::new(
        346,
        "0346_business_billing",
        include_str!("../../../migrations/0346_business_billing.sql"),
    ),
    Migration::new(
        347,
        "0347_business_billing_functions",
        include_str!("../../../migrations/0347_business_billing_functions.sql"),
    ),
    Migration::new(
        348,
        "0348_business_closing",
        include_str!("../../../migrations/0348_business_closing.sql"),
    ),
    Migration::new(
        349,
        "0349_business_software",
        include_str!("../../../migrations/0349_business_software.sql"),
    ),
    Migration::new(
        458,
        "0458_business_mandates",
        include_str!("../../../migrations/0458_business_mandates.sql"),
    ),
    Migration::new(
        539,
        "0539_business_final",
        include_str!("../../../migrations/0539_business_final.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// The samples of [`kit_contract::shared::closure::ClosureParticipant`] of this module.
pub const CLOSURE_CASES: &str = include_str!("../closure.json");

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "business"
);

kit_events::published!(BusinessEvent: source = "business", module = crate::Storage, subscribers = [
    "messages" => [
        "business.userInvited.v1",
        "business.userRemoved.v1",
        "business.approvalNeeded.v1",
        "business.changeRequested.v1",
        "business.changeApplied.v1",
        "business.accountClosed.v1",
        "business.supplierChanged.v1",
        "business.positionWarning.v1",
        "business.orderDecided.v1",
        "business.bulkChecked.v1",
        "business.bulkFinished.v1",
        "business.invoicePaid.v1",
    ],
]);

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum BusinessError(Codes) {
        /// Service, account or amount outside the rights.
        RightMissing = RIGHT_MISSING, PermissionDenied, No;
        /// Outside accountant given more than view and export.
        ExternalUserLimited = EXTERNAL_USER_LIMITED, FailedPrecondition, No;
        /// Removal or change of the last administrator.
        LastAdministrator = LAST_ADMINISTRATOR, FailedPrecondition, No;
        /// Not enough eligible approvers.
        ApproversMissing {
            missing: u32,
            missing_group_a: u32,
            missing_group_b: u32,
        } = APPROVERS_MISSING, FailedPrecondition, No;
        /// Order is decided, expired, withdrawn or executing.
        OrderNotOpen = ORDER_NOT_OPEN, FailedPrecondition, No;
        /// Vote on an old content version.
        ContentChanged = CONTENT_CHANGED, FailedPrecondition, No;
        /// Fixed order not respected.
        OrderOfApproval = ORDER_OF_APPROVAL, FailedPrecondition, No;
        /// Creator votes on an own order.
        OwnOrder = OWN_ORDER, PermissionDenied, No;
        /// A change of the same item is open.
        ChangeWaiting = CHANGE_WAITING, AlreadyExists, No;
        /// Expired, used or wrong person.
        InvitationInvalid = INVITATION_INVALID, PermissionDenied, No;
        /// Above lines or size.
        FileTooLarge = FILE_TOO_LARGE, FailedPrecondition, No;
        /// Virus check failed.
        FileUnsafe = FILE_UNSAFE, FailedPrecondition, No;
        /// Format not recognised or invalid.
        FileUnreadable { rows: Vec<u32> } = FILE_UNREADABLE, FailedPrecondition, No;
        /// Same items hash and source wallet.
        FileAlreadySent = FILE_ALREADY_SENT, AlreadyExists, No;
        /// Faulty lines not corrected or left out.
        FaultyLines = FAULTY_LINES, FailedPrecondition, No;
        /// No cover on the execution day.
        FileNotCovered = FILE_NOT_COVERED, FailedPrecondition, No;
        /// All lines already sent.
        FileNotStoppable = FILE_NOT_STOPPABLE, FailedPrecondition, No;
        /// Proposed or waiting supplier.
        SupplierNotUsable {
            usable_from: Option<kit_ids::Instant>,
        } = SUPPLIER_NOT_USABLE, FailedPrecondition, No;
        /// Confirmation by the proposer.
        SupplierSamePerson = SUPPLIER_SAME_PERSON, PermissionDenied, No;
        /// Removal of a payer with money.
        PayerHasPaid = PAYER_HAS_PAID, FailedPrecondition, No;
        /// Change of a sent invoice.
        InvoiceLocked = INVOICE_LOCKED, FailedPrecondition, No;
        /// Credit note above the invoice.
        CreditTooHigh = CREDIT_TOO_HIGH, FailedPrecondition, No;
        /// Signature, address, time or replay.
        ApiRequestRefused = API_REQUEST_REFUSED, PermissionDenied, No;
        /// Payment outside the technical rights or daily limit.
        TechnicalUserLimit = TECHNICAL_USER_LIMIT, PermissionDenied, No;
        /// Closing with open items.
        ObligationsOpen = OBLIGATIONS_OPEN, FailedPrecondition, No;
    }
}

/// The readers of the files of companies, for the changed inputs of `tools/fuzz` (`VER-092`).
/// Each says whether it took the file.
#[cfg(feature = "suite")]
pub mod readers {
    use crate::{debit_csv, file_csv, file_xml};

    /// A salary file in the own template.
    #[must_use]
    pub fn payments_csv(bytes: &[u8]) -> bool {
        file_csv::read(bytes, false).is_ok()
    }

    /// A salary file as a spreadsheet writes it.
    #[must_use]
    pub fn payments_spreadsheet(bytes: &[u8]) -> bool {
        file_csv::read(bytes, true).is_ok()
    }

    /// A salary file in ISO 20022 (`pain.001`).
    #[must_use]
    pub fn payments_xml(bytes: &[u8]) -> bool {
        file_xml::read(bytes).is_ok()
    }

    /// A file of direct debits.
    #[must_use]
    pub fn debits_csv(bytes: &[u8]) -> bool {
        debit_csv::read(bytes).is_ok()
    }
}

/// The checks that every implementation of [`BusinessApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{BusinessError, CASES, Codes, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        // A file without cover is found by the job of the execution day, which no operation is.
        run_all::<_, BusinessError>(bench, OPERATIONS, CASES, &[Codes::FILE_NOT_COVERED.code()])
            .await
    }
}
