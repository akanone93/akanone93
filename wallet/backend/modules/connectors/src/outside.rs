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

use crate::owners::CallOwner;
use crate::statements::Trust;
use crate::{
    ConnectorAnswerClass, ConnectorBuildContentRequest, ConnectorBuildContentResponse,
    ConnectorDetail, ConnectorHandleResultRequest,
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
}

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
    /// Age at which an open call without a movement is reported.
    pub unknown_alert_age: Duration,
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
        }
    }
}

/// The parts around the module.
pub trait Ports: Send + Sync + 'static {
    /// The settings in force.
    fn settings(&self) -> Arc<Settings>;
    /// The program of a connector.
    fn program(&self, connector_id: &str) -> Option<Arc<dyn Program>>;
    /// The part of a module that owns calls.
    fn owner(&self, module: &str) -> Option<Arc<dyn Owner>>;
    /// The keys with which statements are proven.
    fn trust(&self) -> Arc<Trust>;
    /// Connections for work that goes on after the caller has its answer.
    fn context(&self) -> Context;
    /// Alerts staff and watch.
    fn alarm(&self, connector_id: &str, what: Alarm);
}
