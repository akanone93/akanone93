// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands around the module: the connector programs, the owners of calls and the parts
//! that the composition root gives it. Nothing here is trusted.

use core::future::Future;
use core::pin::Pin;
use core::time::Duration;
use std::sync::Arc;

use kit_contract::PersonalText;
use kit_db::Context;
use kit_ids::Instant;

use crate::owners::{CallOwner, CallbackHandler};
use crate::statements::Trust;
use crate::{
    ConnectorAnswerClass, ConnectorBuildContentRequest, ConnectorBuildContentResponse,
    ConnectorDetail, ConnectorHandleCallbackRequest, ConnectorHandleCallbackResponse,
    ConnectorHandleResultRequest, ConnectorInboundAnswer, ConnectorInboundCallback,
    ConnectorRefusalReason,
};

/// A future of a part around the module.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What a health check says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthWord {
    /// Ready.
    Ok,
    /// It works, but not fully.
    Limited,
    /// It does not work.
    Down,
}

/// What program and gate say about themselves (`CNX-004`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// Identity of the gate, as its certificate proves it.
    pub gate: String,
    /// Types of the contract.
    pub types: Vec<String>,
    /// Version of program and gate.
    pub version: String,
    /// The build.
    pub build_id: [u8; 32],
    /// Operations that are offered.
    pub operations: Vec<String>,
    /// Digest of the registration that the gate holds.
    pub digest: [u8; 32],
}

/// The answer of a health check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthAnswer {
    /// The state.
    pub state: HealthWord,
    /// What the program and its gate are.
    pub said: Description,
}

/// One attempt of a request, as it is handed to the program. It has no `Debug`: the content can
/// hold secrets.
#[derive(Clone)]
pub struct Exchange {
    /// Connector.
    pub connector_id: String,
    /// Operation.
    pub operation: String,
    /// One per intention.
    pub request_key: String,
    /// One per request key.
    pub request_number: i64,
    /// From 1.
    pub attempt: i32,
    /// The answer must be here by then.
    pub deadline: Instant,
    /// Instruction of the engine, only with money.
    pub instruction: Option<String>,
    /// Permit of the guard, only with money.
    pub permit: Option<String>,
    /// Registered purpose, only without money.
    pub purpose: Option<String>,
    /// Registered target of a delivery, to which alone the gate sends it.
    pub target_ref: Option<String>,
    /// The content.
    pub content: Vec<PersonalText>,
}

/// A question about a request that was sent. It never executes anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inquiry {
    /// Connector.
    pub connector_id: String,
    /// The operation that is asked about.
    pub operation: String,
    /// Key of the request.
    pub request_key: String,
    /// Number of the request.
    pub request_number: i64,
    /// When it was sent first.
    pub first_sent_at: Instant,
    /// When it was sent last.
    pub last_sent_at: Instant,
    /// The instant after which the gate lets nothing out, only with money.
    pub not_after: Option<Instant>,
    /// Whether the external system had accepted it.
    pub was_accepted: bool,
    /// The answer must be here by then.
    pub deadline: Instant,
}

/// The answer of a program. It has no `Debug`: the content can hold secrets.
#[derive(Clone)]
pub struct Reply {
    /// The class.
    pub class: ConnectorAnswerClass,
    /// The detail.
    pub detail: Option<ConnectorDetail>,
    /// False if the same request would fail again.
    pub repeat_useful: bool,
    /// Earliest time of the next attempt.
    pub retry_after: Option<Instant>,
    /// Time of the final result.
    pub expected_by: Option<Instant>,
    /// Reference of the external system.
    pub external_ref: Option<String>,
    /// Code of the external system.
    pub external_code: Option<String>,
    /// Signed statement `outcome`.
    pub statement: Option<String>,
    /// Content of the answer; never stored.
    pub content: Vec<PersonalText>,
    /// What is recorded about the messages.
    pub record: Option<Box<Masking>>,
}

/// A message as it arrived, sealed for the program. It has no `Debug`.
#[derive(Clone)]
pub struct Raw {
    /// Connector.
    pub connector_id: String,
    /// The sealed original, in parts.
    pub sealed_parts: Vec<String>,
    /// Hash of the original.
    pub raw_hash: String,
    /// When it arrived.
    pub received_at: Instant,
}

/// What the program makes of a message. It has no `Debug`.
#[derive(Clone)]
pub enum Reading {
    /// The sender or the time is not proven, or a limit is exceeded.
    Refused(ConnectorRefusalReason),
    /// Proven, but it cannot be read.
    Unreadable,
    /// The callbacks in it.
    Read(Vec<ConnectorInboundCallback>),
}

/// The answer to an external system. It has no `Debug`: it can name a person.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpAnswer {
    /// HTTP status.
    pub status: u32,
    /// Headers.
    pub headers: Vec<(String, String)>,
    /// Body in parts.
    pub body_parts: Vec<String>,
}

/// The part of a module that stores callbacks. Every [`CallbackHandler`] with the messages of
/// the contract is one.
pub trait Receiver: Send + Sync {
    /// Stores a callback; `None` if the owner could not.
    fn take(
        &self,
        callback: ConnectorHandleCallbackRequest,
    ) -> Later<'_, Option<ConnectorHandleCallbackResponse>>;
}

impl<T> Receiver for T
where
    T: CallbackHandler<
            Callback = ConnectorHandleCallbackRequest,
            Decision = ConnectorHandleCallbackResponse,
        >,
{
    fn take(
        &self,
        callback: ConnectorHandleCallbackRequest,
    ) -> Later<'_, Option<ConnectorHandleCallbackResponse>> {
        Box::pin(async move { self.handle_callback(callback).await.ok() })
    }
}

pub use crate::handed::{
    CredentialReport, FileRead, GateAnswer, Lines, ListedFile, Masking, Message, NewTarget,
    ReadFile, ReadLine,
};

/// A connector program, reached over mutual TLS.
pub trait Program: Send + Sync {
    /// The identity that the transport has proven with the certificate (`CNX-002`).
    fn identity(&self) -> String;
    /// Asks program and gate for their health; `None` if nothing readable came.
    fn health(&self) -> Later<'_, Option<HealthAnswer>>;
    /// Makes one attempt; `None` if the connection broke or the answer cannot be read.
    fn send(&self, request: Exchange) -> Later<'_, Option<Reply>>;
    /// Enquires; `None` as above.
    fn enquire(&self, inquiry: Inquiry) -> Later<'_, Option<Reply>>;
    /// Proves the sender and the time of a message, then reads it (`CNX-040`); `None` if
    /// nothing readable came.
    fn read_callback(&self, raw: Raw) -> Later<'_, Option<Reading>>;
    /// Writes the answer in the form of the external system; `None` as above.
    fn write_answer(
        &self,
        connector_id: String,
        answer: ConnectorInboundAnswer,
    ) -> Later<'_, Option<HttpAnswer>>;
    /// The files of a kind that the external system offers; `None` if it cannot be asked.
    fn list_files(&self, connector_id: String, kind: String) -> Later<'_, Option<Vec<ListedFile>>>;
    /// Fetches a file, sealed for the program; `None` if it did not arrive completely.
    fn fetch_file(&self, connector_id: String, name: String) -> Later<'_, Option<Vec<String>>>;
    /// Reads a sealed file in a process of its own that ends afterwards (`CNX-057`);
    /// `None` if it could not be asked.
    fn read_file(
        &self,
        connector_id: String,
        kind: String,
        sealed_parts: Vec<String>,
    ) -> Later<'_, Option<FileRead>>;
    /// Writes one payment file under a temporary name, compares it, renames it and sends it
    /// (`CNX-055`). The gate compares every line with its permit and sends nothing of the
    /// file if one does not fit (`CNX-056`). One answer for each line, in their order, each
    /// with its own statement; `None` if nothing readable came back.
    fn put_file(
        &self,
        connector_id: String,
        name: String,
        lines: Vec<Exchange>,
    ) -> Later<'_, Option<Vec<Reply>>>;
    /// What the gate holds; `None` if it cannot be asked.
    fn credentials(&self, connector_id: String) -> Later<'_, Option<Vec<CredentialReport>>>;
    /// Hands a signed change to the gate, unchanged. `Refused` if the test failed.
    fn change_credential(
        &self,
        connector_id: String,
        name: String,
        action: crate::ConnectorCredentialAction,
        change_id: String,
    ) -> Later<'_, Option<GateAnswer<CredentialReport>>>;
    /// Registers a target in the gate, which returns the public key of a new pair.
    fn put_target(
        &self,
        connector_id: String,
        target: NewTarget,
    ) -> Later<'_, Option<GateAnswer<String>>>;
    /// Delivers a test file without customer data.
    fn test_target(
        &self,
        connector_id: String,
        target_ref: String,
    ) -> Later<'_, Option<GateAnswer<()>>>;
    /// Destroys the key pair of a target.
    fn remove_target(
        &self,
        connector_id: String,
        target_ref: String,
    ) -> Later<'_, Option<GateAnswer<()>>>;
    /// Takes a signed stop order for itself and its gate; true once both hold it.
    fn stop(&self, statement: String) -> Later<'_, bool>;
}

/// The owner of calls, in a form that can be held. Every [`CallOwner`] with the messages of the
/// contract is one.
pub trait Owner: Send + Sync {
    /// The content of one attempt; `None` if the owner could not give it.
    fn build(
        &self,
        request: ConnectorBuildContentRequest,
    ) -> Later<'_, Option<ConnectorBuildContentResponse>>;
    /// Hands a result over; true once it is stored.
    fn handle(&self, result: ConnectorHandleResultRequest) -> Later<'_, bool>;
}

impl<T> Owner for T
where
    T: CallOwner<
            BuildRequest = ConnectorBuildContentRequest,
            Content = ConnectorBuildContentResponse,
            Result = ConnectorHandleResultRequest,
        >,
{
    fn build(
        &self,
        request: ConnectorBuildContentRequest,
    ) -> Later<'_, Option<ConnectorBuildContentResponse>> {
        Box::pin(async move { self.build_content(request).await.ok() })
    }

    fn handle(&self, result: ConnectorHandleResultRequest) -> Later<'_, bool> {
        Box::pin(async move { self.handle_result(result).await.is_ok() })
    }
}

/// What staff and watch are alerted about. It names no content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alarm {
    /// A certificate does not name the registered identity.
    SenderNotProven,
    /// Program or gate differ from the registration.
    ManifestDiffers,
    /// Instruction or permit was refused.
    PermitRefused,
    /// The owner built other content.
    ContentChanged,
    /// A statement is missing, void or differs from the answer.
    StatementVoid,
    /// A result contradicts a final state.
    Contradiction,
    /// A file has a name that leaves its folder.
    FileName,
    /// A change of a credential or target without valid signatures.
    CredentialUnsigned,
    /// The gate refused an address.
    Address,
    /// The external system refused the credential.
    CredentialRefused,
    /// One message ID came with another content.
    MessageChanged,
    /// Program or gate did not take a stop order.
    StopNotTold,
}

/// Limits and times of §9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Calls of one connector at the same time, in the whole cell.
    pub slots: u32,
    /// Direct calls that may wait for a slot, in the whole cell.
    pub queue: u32,
    /// Instances of the part; each uses an equal share.
    pub instances: u32,
    /// Longest content of an answer, in bytes.
    pub answer_bytes: usize,
    /// Share of failures in percent that opens a breaker.
    pub breaker_percent: i32,
    /// Fewest calls for that share.
    pub breaker_calls: i64,
    /// Time in which they are counted.
    pub breaker_window: Duration,
    /// Failures in a row that open a breaker.
    pub breaker_row: i32,
    /// First pause.
    pub breaker_pause: Duration,
    /// Longest pause.
    pub breaker_longest: Duration,
    /// Good probes in a row that close it.
    pub breaker_probes: i32,
    /// First delay before a stored call is sent again.
    pub retry_first: Duration,
    /// Longest delay.
    pub retry_longest: Duration,
    /// Delays between enquiries; the last one repeats.
    pub enquiry_schedule: Vec<Duration>,
    /// Largest callback, in bytes (`connector.callbackMaxSize`).
    pub callback_bytes: usize,
    /// Refusals of one sender in a minute before it is refused unread.
    pub refusal_limit: i32,
    /// How long a callback waits for its call (`connector.matchWait`).
    pub match_wait: Duration,
    /// Largest file, in bytes.
    pub file_bytes: u64,
    /// Most lines of a file.
    pub file_lines: usize,
    /// How long after its time an expected file is missing (`connector.fileLateAfter`).
    pub file_late: Duration,
    /// How long a connector drains before it can be retired (`connector.drainMinimum`).
    pub drain_minimum: Duration,
    /// The days before its end at which a credential is told (`connector.credentialWarning`).
    pub credential_warning: Vec<u32>,
    /// Age at which an open call without a movement is reported.
    pub unknown_alert_age: Duration,
    /// `connector.reportMaxAge`.
    pub report_max_age: Duration,
    /// The most months between two checks of an outside model (`aml.modelReviewMonths`). While it
    /// is not known, no answer of a model is taken.
    pub model_review_months: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        let seconds = Duration::from_secs;
        Self {
            slots: 20,
            queue: 100,
            instances: 1,
            answer_bytes: 1 << 20,
            breaker_percent: 50,
            breaker_calls: 20,
            breaker_window: seconds(30),
            breaker_row: 5,
            breaker_pause: seconds(15),
            breaker_longest: seconds(300),
            breaker_probes: 5,
            retry_first: Duration::from_millis(500),
            retry_longest: seconds(30),
            enquiry_schedule: [10, 30, 120, 600, 1800].into_iter().map(seconds).collect(),
            unknown_alert_age: seconds(1800),
            report_max_age: seconds(180 * 86_400),
            model_review_months: None,
            callback_bytes: 1 << 20,
            refusal_limit: 20,
            match_wait: seconds(120),
            file_bytes: 64 << 20,
            file_lines: 100_000,
            file_late: seconds(3600),
            drain_minimum: seconds(7 * 86_400),
            credential_warning: vec![60, 30, 14, 7, 1],
        }
    }
}

/// What the register of processing says about one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Processing {
    /// No such entry for this receiver.
    Unknown,
    /// The receiver is in a place that is not permitted.
    PlaceNotPermitted,
    /// Registered, in a permitted place.
    Permitted,
}

/// The conformance suite, a program of its own.
pub trait Suite: Send + Sync {
    /// Runs every case for a connector against its simulator or test system and returns the
    /// signed report.
    fn run(
        &self,
        connector_id: String,
        against: String,
    ) -> Later<'_, Option<crate::ConnectorReport>>;
}

/// The parts around the module.
pub trait Ports: Send + Sync + 'static {
    /// The part's own copy of what proves a signature of a release.
    fn signers(&self) -> Arc<dyn configuration::sign::Trust>;
    /// Whether a text key has its text in all languages.
    fn text_complete(&self, text_key: &str) -> bool;
    /// Whether a program or one of its hosts is known to belong to a simulator.
    fn simulated(&self, program: &str, hosts: &[&str]) -> bool;
    /// What the register of processing says about an entry, its receiver and its place
    /// (`CNS-070`).
    fn processing(&self, entry: &str, receiver: &str, location: &str) -> Processing;
    /// The settings in force.
    fn settings(&self) -> Arc<Settings>;
    /// The program of a connector.
    fn program(&self, connector_id: &str) -> Option<Arc<dyn Program>>;
    /// The part of a module that owns calls.
    fn owner(&self, module: &str) -> Option<Arc<dyn Owner>>;
    /// The part of a module that stores callbacks.
    fn receiver(&self, module: &str) -> Option<Arc<dyn Receiver>>;
    /// The part of a module that stores the lines of files.
    fn lines(&self, module: &str) -> Option<Arc<dyn Lines>>;
    /// The keys with which statements are proven.
    fn trust(&self) -> Arc<Trust>;
    /// The `calendar` document in force for the country and institution of a connector
    /// (`CFG-100`); none where none is in force.
    fn calendar(&self, connector_id: &str) -> Option<Arc<serde_json::Value>>;
    /// Connections for work that goes on after the caller has its answer.
    fn context(&self) -> Context;
    /// Alerts staff and watch.
    fn alarm(&self, connector_id: &str, what: Alarm);
    /// The suite, where one runs in this cell.
    fn suite(&self) -> Option<Arc<dyn Suite>>;
    /// The Ed25519 public keys of the environment `test` that sign conformance reports.
    fn report_keys(&self) -> Vec<[u8; 32]>;
}
