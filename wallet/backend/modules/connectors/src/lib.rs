// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one way to external systems: calls, callbacks, files, targets and the protection
//! against slow and failing systems.
//!
//! Other modules see `ConnectorsApi`, its types, [`ConnectorError`] and the traits that an owner
//! of a call, callback or file implements. Trait, types and the table of operations are generated
//! from `docs/modules/connectors.md` and `proto/wallet/v1/connectors.proto`.

mod answer;
mod brought;
mod calendar;
mod callbacks;
mod calls;
mod checks;
mod classify;
mod contract;
mod credentials;
mod decode;
mod evidence;
mod fault;
mod files;
mod foreign;
mod gate;
mod handed;
mod handover;
mod interface;
mod items;
mod lane;
mod lists;
mod module;
mod once;
mod outcomes;
mod outgoing;
mod outside;
mod owners;
mod processing;
mod protect;
mod queries;
mod records;
mod registry;
mod release;
mod reports;
mod rules;
mod seal;
mod send;
mod settings;
mod slots;
mod statements;
mod targets;
mod tell;

pub use checks::usable;
pub use evidence::{Signed, behaviour_hash};
pub use interface::*;
pub use module::ConnectorModule;
pub use outside::{
    Alarm, CredentialReport, Description, Exchange, FileRead, GateAnswer, HealthAnswer, HealthWord,
    HttpAnswer, Inquiry, Later, Lines, ListedFile, Masking, Message, NewTarget, Owner, Ports,
    Processing, Program, Raw, ReadFile, ReadLine, Reading, Receiver, Reply, Settings, Suite,
};
pub use owners::{CallOwner, CallbackHandler, FileHandler};
pub use registry::{OperationKind, OperationSpec, Registration};
pub use reports::{REQUIRED_CASES, provable, report_content, type_cases};
pub use rules::{CallbackSpec, FileSpec, ModelCheck, Rules, Translation};
pub use statements::{Order, Trust, Wanted};

use kit_contract::Code;
use kit_db::Migration;
use kit_errors::codes::connectors::Connectors;
use kit_ids::Instant;

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "connector"
);

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        180,
        "0180_connector",
        include_str!("../../../migrations/0180_connector.sql"),
    ),
    Migration::new(
        181,
        "0181_connector_calls",
        include_str!("../../../migrations/0181_connector_calls.sql"),
    ),
    Migration::new(
        182,
        "0182_connector_items",
        include_str!("../../../migrations/0182_connector_items.sql"),
    ),
    Migration::new(
        183,
        "0183_connector_protection",
        include_str!("../../../migrations/0183_connector_protection.sql"),
    ),
    Migration::new(
        184,
        "0184_connector_rules",
        include_str!("../../../migrations/0184_connector_rules.sql"),
    ),
    Migration::new(
        185,
        "0185_connector_callbacks",
        include_str!("../../../migrations/0185_connector_callbacks.sql"),
    ),
    Migration::new(
        186,
        "0186_connector_files",
        include_str!("../../../migrations/0186_connector_files.sql"),
    ),
    Migration::new(
        187,
        "0187_connector_records",
        include_str!("../../../migrations/0187_connector_records.sql"),
    ),
    Migration::new(
        188,
        "0188_connector_credentials",
        include_str!("../../../migrations/0188_connector_credentials.sql"),
    ),
    Migration::new(
        189,
        "0189_connector_release",
        include_str!("../../../migrations/0189_connector_release.sql"),
    ),
    Migration::new(
        190,
        "0190_connector_calendar",
        include_str!("../../../migrations/0190_connector_calendar.sql"),
    ),
    Migration::new(
        191,
        "0191_connector_targets",
        include_str!("../../../migrations/0191_connector_targets.sql"),
    ),
    Migration::new(
        192,
        "0192_connector_reports",
        include_str!("../../../migrations/0192_connector_reports.sql"),
    ),
    Migration::new(
        193,
        "0193_connector_live",
        include_str!("../../../migrations/0193_connector_live.sql"),
    ),
    Migration::new(
        194,
        "0194_connector_requests",
        include_str!("../../../migrations/0194_connector_requests.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the connectors refuse. Nothing is sent when they do. An outcome that is not known
    /// (`WLT-1604`) is no refusal and therefore no variant.
    ///
    /// The advice is to try again shortly for `CONNECTOR_BUSY`, `new_intention` for
    /// `CONNECTOR_CLOSED` and `NO_ANSWER`, because nothing was changed, and `no` for all others.
    pub enum ConnectorError(Connectors) {
        /// No connector with this ID or of this type.
        ConnectorUnknown = CONNECTOR_UNKNOWN, NotFound, No;
        /// The connector is closed, paused or draining.
        ConnectorClosed { next_opening: Option<Instant> } = CONNECTOR_CLOSED, Unavailable, NewIntention;
        /// Slots and queue are full, or the number for a minute is reached.
        ConnectorBusy = CONNECTOR_BUSY, ResourceExhausted, After(core::time::Duration::from_secs(2));
        /// Manifest and document do not cover the operation.
        OperationNotSupported = OPERATION_NOT_SUPPORTED, FailedPrecondition, No;
        /// The other side refused without a more precise reason.
        ExternalRefused = EXTERNAL_REFUSED, FailedPrecondition, No;
        /// A reading got no usable answer in time.
        NoAnswer = NO_ANSWER, Unavailable, NewIntention;
        /// Program or gate refused instruction or permit.
        PermitInvalid = PERMIT_INVALID, PermissionDenied, No;
        /// A registration or change of a credential lacks valid signatures.
        SignatureMissing = SIGNATURE_MISSING, PermissionDenied, No;
        /// No passed, recent and well signed report for this build and these settings.
        ReportMissing = REPORT_MISSING, FailedPrecondition, No;
        /// A check of the connector document failed.
        ConnectorDocumentInvalid { findings: Vec<Code> } = CONNECTOR_DOCUMENT_INVALID, InvalidArgument, No;
        /// An operation that needs a consent came without its ID.
        ConsentReferenceMissing = CONSENT_REFERENCE_MISSING, InvalidArgument, No;
        /// The state of connector, call, file, credential or item forbids the action.
        IllegalState = ILLEGAL_STATE, FailedPrecondition, No;
        /// A simulator was registered in `live`.
        SimulatorInLive = SIMULATOR_IN_LIVE, FailedPrecondition, No;
        /// The test with the new credential failed; the old one stays.
        CredentialRefused = CREDENTIAL_REFUSED, FailedPrecondition, No;
        /// The connector is retired too early.
        OpenWork { calls: u32, callbacks: u32, files: u32 } = OPEN_WORK, FailedPrecondition, No;
        /// Host, port or resolved address is not registered.
        AddressNotAllowed = ADDRESS_NOT_ALLOWED, PermissionDenied, No;
        /// A text for the model of a supplier still holds personal data.
        ContentNotRedacted = CONTENT_NOT_REDACTED, InvalidArgument, No;
        /// The target of a file delivery is not known, not tested or removed.
        TargetNotActive = TARGET_NOT_ACTIVE, FailedPrecondition, No;
        /// A message or program is not proven to come from its sender.
        SenderNotProven = SENDER_NOT_PROVEN, PermissionDenied, No;
        /// A file failed a check.
        FileInvalid { lines: Vec<u32>, faults: Vec<Code> } = FILE_INVALID, InvalidArgument, No;
        /// A processed file came again with other content.
        FileChanged = FILE_CHANGED, AlreadyExists, No;
        /// An earlier file is missing.
        FileOutOfSequence = FILE_OUT_OF_SEQUENCE, FailedPrecondition, No;
    }
}

/// The checks that every implementation of `ConnectorsApi` passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};
    use kit_errors::codes::connectors::Connectors as Codes;

    use crate::{CASES, ConnectorError, OPERATIONS};

    /// A check of the connector document, a change of its use and the registration of a
    /// simulator. They are changes of configuration; no operation of the table gives them.
    const ELSEWHERE: &[Codes] = &[
        Codes::CONNECTOR_DOCUMENT_INVALID,
        Codes::SIMULATOR_IN_LIVE,
        Codes::OPEN_WORK,
    ];

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        let elsewhere: Vec<_> = ELSEWHERE
            .iter()
            .map(|code| kit_errors::Registered::from(*code).code())
            .collect();
        run_all::<_, ConnectorError>(bench, OPERATIONS, CASES, &elsewhere).await
    }
}
