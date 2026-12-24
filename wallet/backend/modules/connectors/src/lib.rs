// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one way to external systems: calls, callbacks, files, targets and the protection
//! against slow and failing systems.
//!
//! Other modules see [`ConnectorError`] and the traits that an owner of a call, callback or
//! file implements. The operations stand in `proto/wallet/v1/connectors.proto`.

mod owners;

pub use owners::{CallOwner, CallbackHandler, FileHandler};

use kit_contract::Code;
use kit_errors::codes::connectors::Connectors;
use kit_ids::Instant;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the connectors refuse. Nothing is sent when they do. An outcome that is not known
    /// (`WLT-1604`) is no refusal and therefore no variant.
    pub enum ConnectorError(Connectors) {
        /// No connector with this ID or of this type.
        ConnectorUnknown = CONNECTOR_UNKNOWN;
        /// The connector is closed, paused or draining.
        ConnectorClosed { next_opening: Option<Instant> } = CONNECTOR_CLOSED;
        /// Slots and queue are full, or the number for a minute is reached.
        ConnectorBusy = CONNECTOR_BUSY;
        /// Manifest and document do not cover the operation.
        OperationNotSupported = OPERATION_NOT_SUPPORTED;
        /// The other side refused without a more precise reason.
        ExternalRefused = EXTERNAL_REFUSED;
        /// A reading got no usable answer in time.
        NoAnswer = NO_ANSWER;
        /// Program or gate refused instruction or permit.
        PermitInvalid = PERMIT_INVALID;
        /// A registration or change of a credential lacks valid signatures.
        SignatureMissing = SIGNATURE_MISSING;
        /// No passed, recent and well signed report for this build and these settings.
        ReportMissing = REPORT_MISSING;
        /// A check of the connector document failed.
        ConnectorDocumentInvalid { findings: Vec<Code> } = CONNECTOR_DOCUMENT_INVALID;
        /// An operation that needs a consent came without its ID.
        ConsentReferenceMissing = CONSENT_REFERENCE_MISSING;
        /// The state of connector, call, file, credential or item forbids the action.
        IllegalState = ILLEGAL_STATE;
        /// A simulator was registered in `live`.
        SimulatorInLive = SIMULATOR_IN_LIVE;
        /// The test with the new credential failed; the old one stays.
        CredentialRefused = CREDENTIAL_REFUSED;
        /// The connector is retired too early.
        OpenWork { calls: u32, callbacks: u32, files: u32 } = OPEN_WORK;
        /// Host, port or resolved address is not registered.
        AddressNotAllowed = ADDRESS_NOT_ALLOWED;
        /// A text for the model of a supplier still holds personal data.
        ContentNotRedacted = CONTENT_NOT_REDACTED;
        /// The target of a file delivery is not known, not tested or removed.
        TargetNotActive = TARGET_NOT_ACTIVE;
        /// A message or program is not proven to come from its sender.
        SenderNotProven = SENDER_NOT_PROVEN;
        /// A file failed a check.
        FileInvalid { lines: Vec<u32>, faults: Vec<Code> } = FILE_INVALID;
        /// A processed file came again with other content.
        FileChanged = FILE_CHANGED;
        /// An earlier file is missing.
        FileOutOfSequence = FILE_OUT_OF_SEQUENCE;
    }
}
