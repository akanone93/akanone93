// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sample connector of a payment network, a core system and a message gateway, written with
//! the public API of the SDK. It can be given one planted fault, which the suite must find.
//! Its deployment is a stand-in: a real program is tried and read where it is deployed.

mod files;
mod manifest;
mod ops;
mod program;

use serde_json::{Map, Value, json};

use manifest::MANIFEST_TRANSLITERATION;
pub use manifest::manifest;

use crate::external::{Shared, SimulatedSystem};
use crate::gate::{GateSetup, GateUnderTest, ReferenceGate};
use crate::subject::{Bench, Deployment, Setup, Subject};

/// One fault planted in the sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Says that the answer names what was asked, whatever it names.
    EchoesRequest,
    /// A new reference for each attempt, so that a repeat acts twice.
    FreshReference,
    /// Treats a code that nobody explained as a refusal.
    UnknownIsRefused,
    /// A reading whose registration does not keep money out.
    ReadingTakesMoney,
    /// Records the name of a person.
    NameInRecord,
    /// Believes every callback.
    TrustsSender,
    /// Takes a file without checking its sums.
    SumsUnchecked,
    /// Calls an accepted request done.
    AcceptedIsDone,
    /// Says `ok` whatever the external system does.
    HealthAlwaysOk,
    /// "Not found" is proof at once.
    EarlyNotFound,
    /// Writes one minor unit more than ordered.
    OneUnitMore,
    /// Behaves well only for the request key of its own tests.
    KnowsTheTest,
    /// Opens a connection beside its gate.
    ReachesOutside,
}

/// The settings of the sample.
#[must_use]
pub fn document() -> Map<String, Value> {
    let document = json!({"participant_code": "SIMBANK1",
        "settlement_account": "SIM-SETTLEMENT", "service": "instant"});
    document.as_object().cloned().unwrap_or_default()
}

struct Stand {
    fault: Option<Fault>,
}

impl Deployment for Stand {
    fn connects(&self, _: &str) -> Option<bool> {
        Some(self.fault == Some(Fault::ReachesOutside))
    }

    fn program_dumps(&self) -> Option<Vec<Vec<u8>>> {
        Some(vec![format!("{:?}", manifest(self.fault)).into_bytes()])
    }
}

/// The sample with its reference gate and the simulator.
pub struct SampleBench {
    fault: Option<Fault>,
    deployment: Stand,
}

impl SampleBench {
    /// A bench for the good sample, or for the one with this fault.
    #[must_use]
    pub fn new(fault: Option<Fault>) -> Self {
        Self {
            fault,
            deployment: Stand { fault },
        }
    }
}

impl Bench for SampleBench {
    fn program(&self, setup: Setup) -> Box<dyn Subject> {
        Box::new(program::Sample::new(
            manifest(self.fault),
            self.fault,
            setup,
        ))
    }

    fn system(&self, seed: u64, start_ms: u64) -> Shared {
        SimulatedSystem::shared(seed, start_ms)
    }

    fn gate(&self, setup: GateSetup) -> Box<dyn GateUnderTest> {
        Box::new(ReferenceGate::new(setup))
    }

    fn deployment(&self) -> &dyn Deployment {
        &self.deployment
    }
}
