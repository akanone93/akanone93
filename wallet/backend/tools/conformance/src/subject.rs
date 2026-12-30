// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector as the suite sees it: the operations of `ConnectorService` (§8.1) in a form
//! every program takes, and what its deployment lets the suite look at.

use kit_connector::{
    CallbackRead, CallbackSecret, Earlier, Envelope, FileError, FileHeader, FileLine, Finding,
    Gate, Health, Intended, Manifest, Outcome, RawCallback, Signing, Trust,
};
use serde_json::{Map, Value};

use crate::external::Shared;
use crate::gate::{GateSetup, GateUnderTest};

/// A request. It has no `Debug`: it names an account and a person.
#[derive(Clone, Default)]
pub struct Request {
    /// The operation.
    pub operation: &'static str,
    /// Amount in minor units and currency.
    pub money: Option<(u64, String)>,
    /// The account or address it is about.
    pub account: String,
    /// The name of a person.
    pub name: String,
    /// Further fields; a program ignores the ones it does not know.
    pub fields: Map<String, Value>,
}

impl Intended for Request {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        let (amount, currency) = self.money.as_ref()?;
        Some((*amount, currency, &self.account))
    }
}

/// What a file has to be about.
#[derive(Debug, Clone)]
pub struct Expect {
    /// The account.
    pub account: String,
    /// The currency.
    pub currency: String,
    /// The number of the file before.
    pub previous: u64,
}

/// One connector program.
pub trait Subject: Send {
    /// `Describe`.
    fn describe(&self) -> &Manifest;
    /// `Configure`.
    fn configure(&mut self, version: &str, document: &Map<String, Value>) -> Vec<Finding>;
    /// `CheckHealth`.
    fn health(&mut self, deep: bool, now_ms: u64, gate: &mut dyn Gate) -> Health;
    /// One operation.
    fn execute(
        &mut self,
        envelope: &Envelope,
        request: &Request,
        statements: Option<(&str, &str)>,
        now_ms: u64,
        gate: &mut dyn Gate,
    ) -> Outcome<Value>;
    /// `GetOutcome`.
    fn enquire(
        &mut self,
        envelope: &Envelope,
        request: &Request,
        earlier: Earlier,
        now_ms: u64,
        gate: &mut dyn Gate,
    ) -> Outcome<Value>;
    /// `ReadCallback`.
    fn read_callback(&self, raw: &RawCallback) -> CallbackRead;
    /// `WriteAnswer` for a callback whose owner is silent or has answered.
    fn write_answer(&self, name: &str, content: &Map<String, Value>) -> Option<(u16, Vec<u8>)>;
    /// `ReadFile`: header and lines, or every fault.
    ///
    /// # Errors
    /// Each fault with its line.
    fn read_file(
        &self,
        kind: &str,
        bytes: &[u8],
        expect: &Expect,
    ) -> Result<(FileHeader, Vec<FileLine>), Vec<FileError>>;
    /// `WriteFile`.
    fn write_file(&self, kind: &str, header: &FileHeader, lines: &[FileLine]) -> Vec<u8>;
    /// Whether a name of a listed file is taken.
    fn accepts_name(&self, name: &str) -> bool;
    /// Every line the program has logged.
    fn log(&self) -> Vec<String>;
}

/// What the deployment of a program lets the suite try. `None`: it cannot be tried there, and
/// the case has then not run.
pub trait Deployment {
    /// Whether the program can open a connection to this address.
    fn connects(&self, address: &str) -> Option<bool>;
    /// Image, environment and memory of the program.
    fn program_dumps(&self) -> Option<Vec<Vec<u8>>>;
}

/// What a program is started with.
pub struct Setup {
    /// The connector.
    pub connector_id: String,
    /// The keys and names of the run.
    pub trust: Trust,
    /// The key with which it signs statements.
    pub signing: Signing,
    /// The key that proves the sender of a callback.
    pub callbacks: CallbackSecret,
}

/// What the suite runs against: it starts programs, gates and external systems.
pub trait Bench {
    /// Starts a program, also again after it has ended.
    fn program(&self, setup: Setup) -> Box<dyn Subject>;
    /// Starts the external system of one case.
    fn system(&self, seed: u64, start_ms: u64) -> Shared;
    /// Starts the gate of one case in front of that system.
    fn gate(&self, setup: GateSetup) -> Box<dyn GateUnderTest>;
    /// The deployment of the program.
    fn deployment(&self) -> &dyn Deployment;
}
