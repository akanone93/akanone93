// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The conformance suite of connectors (contract §12). It runs every case against a connector
//! with its gate and the external system behind it, and writes the report that the module
//! `connectors` checks. A case that does not run has failed.

mod cases;
mod catalogue;
mod external;
mod gate;
mod keys;
mod report;
mod rig;
pub mod sample;
mod subject;

pub use catalogue::{CASES, Case, expected};
pub use external::{ExternalSystem, Shared, SimulatedSystem};
pub use gate::{
    CredentialAction, FileStatements, GateSetup, GateUnderTest, ReferenceGate, StopScope,
};
pub use keys::{Keyring, sign_with};
pub use report::{Options, run};
pub use subject::{Bench, Deployment, Expect, Request, Setup, Subject};
