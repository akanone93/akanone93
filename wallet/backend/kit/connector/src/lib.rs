// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every connector program does alike (contract §13.4): the envelope, the checks of
//! instruction and permit, the answer classes, repeats and enquiries, time limits, the masked
//! record and reading in a process of its own. A connector adds pure functions that write a
//! message and read an answer; it has no network, file, clock or state of its own.

mod attest;
mod callbacks;
mod files;
mod health;
mod isolate;
mod manifest;
mod permit;
mod program;
mod read;
mod signing;

pub use attest::Attest;
pub use callbacks::{
    CallbackRead, CallbackSecret, CallbackSeen, RawCallback, read_callback, read_raw_callback,
};
pub use files::{FileError, FileHeader, FileLine, check_file, safe_name};
pub use health::Health;
pub use isolate::{IsolateFault, isolated};
pub use manifest::{
    Callback, Enquiry, Finding, Manifest, OperationDecl, Setting, SettingKind, findings,
};
pub use permit::{Ordered, Trust};
pub use program::{Earlier, Program};
pub use read::{ANSWER_BYTES, DEPTH, ELEMENTS, LIST, TEXT_BYTES, strict};
use serde_json::{Map, Value};
pub use signing::{Signer, Signing, hex};

/// How an attempt ended (§4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Carried out.
    Done,
    /// Finally refused.
    Refused,
    /// Taken over, the result comes later.
    Accepted,
    /// Not taken; try later.
    Busy,
    /// Nothing left, or the external system never knew it.
    NotSent,
    /// Everything that is not certain.
    Unknown,
}

/// Why, where the class needs it (§5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// Another cell, environment or connector.
    WrongConnector,
    /// The configuration version is not held.
    ConfigUnknown,
    /// Instruction or permit does not allow this.
    PermitInvalid,
    /// The request cannot be written as a message.
    RequestInvalid,
    /// The time is over before anything was written.
    Expired,
    /// The gate wrote nothing.
    ConnectFailed,
    /// No answer in time.
    Timeout,
    /// The connection broke.
    ConnectionLost,
    /// The answer cannot be read.
    AnswerUnreadable,
    /// The answer names another amount, currency, destination or reference.
    AnswerDiffers,
    /// The gate cannot be reached.
    GateUnavailable,
    /// The message is not one that is registered for the operation.
    NotRegistered,
    /// The highest number or amount for a minute is reached.
    RateReached,
    /// A stop order applies.
    Stopped,
    /// The external system refused the credential.
    AuthenticationFailed,
    /// The external system asks to try later.
    ExternalBusy,
    /// The external system reports a fault.
    ServerError,
    /// A code that no table explains.
    CodeUnknown,
    /// Proof that the external system never knew the request.
    NotKnown,
    /// Not known yet; ask again.
    NotKnownYet,
}

/// Where the values that a permit names stand in a message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Places {
    /// Amount in minor units.
    pub amount: &'static str,
    /// Currency.
    pub currency: &'static str,
    /// Destination.
    pub destination: &'static str,
    /// The reference under which the external system finds it again.
    pub reference: &'static str,
}

/// A message for the external system.
#[derive(Clone, Default)]
pub struct Message {
    /// Its fields.
    pub body: Map<String, Value>,
    /// The finished message of a format with other bytes than JSON; then `body` is empty and
    /// nothing of it may be recorded.
    pub raw: Option<Vec<u8>>,
    /// Where the values of a permit stand.
    pub places: Places,
    /// The only fields that may be recorded; all others are masked.
    pub open: &'static [&'static str],
}

impl Message {
    /// The bytes as they go to the gate.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let fields = || Value::Object(self.body.clone()).to_string().into_bytes();
        self.raw.clone().unwrap_or_else(fields)
    }
}

/// What a connector needs to write a message.
#[derive(Debug, Clone)]
pub struct WriteContext {
    /// The reference to give the external system.
    pub reference: String,
    /// The present time, in milliseconds. Every attempt of a request has the same content, so
    /// only an enquiry may use it.
    pub now_ms: u64,
}

/// What a connector needs to read an answer.
#[derive(Debug, Clone)]
pub struct ReadContext {
    /// The reference that was given.
    pub reference: String,
}

/// Why a request gives no message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestFault;

/// An answer of the external system, already within the limits.
#[derive(Clone)]
pub struct RawAnswer {
    /// Status of the protocol, as with HTTP. Those that decide alone never come here.
    pub status: u16,
    /// Its fields; empty for an operation that reads the bytes itself.
    pub body: Map<String, Value>,
    /// Its bytes.
    pub raw: Vec<u8>,
}

/// What stands in an answer about the payment. An absent value is one that the external
/// system does not repeat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// Amount in minor units.
    pub amount: Option<u64>,
    /// Currency.
    pub currency: Option<String>,
    /// Destination.
    pub destination: Option<String>,
    /// Reference that we gave.
    pub reference: Option<String>,
}

/// What a connector says about an answer. The class follows from the variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading<A> {
    /// Carried out.
    Done {
        /// The content.
        answer: A,
        /// Reference of the external system.
        external_ref: String,
        /// What the answer names.
        seen: Seen,
    },
    /// Refused with a code.
    Refused {
        /// The code.
        code: String,
    },
    /// Taken over.
    Accepted {
        /// Reference of the external system.
        external_ref: Option<String>,
    },
    /// Try later.
    Busy {
        /// When, in milliseconds.
        retry_after_ms: u64,
    },
    /// The external system does not know the request; only for an enquiry.
    Absent,
    /// The external system has the reference already; the program asks for the first result.
    Duplicate,
    /// A reversal is confirmed: nothing of the request stands.
    Reversed {
        /// The word with which it is confirmed.
        code: String,
    },
    /// Everything that is not certain.
    Unknown,
}

/// The values of a request that a permit and an answer must match.
pub trait Intended {
    /// Amount, currency and destination; none for a request without money.
    fn intended(&self) -> Option<(u64, &str, &str)>;
}

/// One operation of a connector: pure functions.
pub trait Operation {
    /// The request.
    type Request: Intended;
    /// The content of an answer.
    type Answer;
    /// Name in the manifest.
    const NAME: &'static str;
    /// Whether an answer is JSON and read before the connector sees it. A connector for another
    /// format checks the limits of §8.4 itself, before it reads.
    const JSON: bool = true;

    /// Writes the message for this request.
    ///
    /// # Errors
    /// A request that the external system cannot take unchanged.
    fn write(request: &Self::Request, cx: &WriteContext) -> Result<Message, RequestFault>;

    /// Says what stands in the answer.
    fn read(request: &Self::Request, answer: &RawAnswer, cx: &ReadContext)
    -> Reading<Self::Answer>;

    /// Says what stands in the answer to an enquiry whose request is no longer known here.
    #[must_use]
    fn read_outcome(_: &RawAnswer, _: &ReadContext) -> Reading<Self::Answer> {
        Reading::Unknown
    }

    /// Writes the question about an earlier request. It never executes anything.
    fn enquiry(cx: &WriteContext) -> Message;
}

/// What the gate did with a message.
pub enum Sent {
    /// Nothing was written, and why.
    NotWritten(Detail),
    /// Written, and the connection broke.
    Lost,
    /// Written, and no answer by the deadline.
    TimedOut,
    /// The answer of the external system.
    Answered {
        /// Status of the protocol, as with HTTP.
        status: u16,
        /// The bytes.
        body: Vec<u8>,
    },
}

/// What goes to the gate with a message (§8.5).
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    /// The operation whose registration the message must fit.
    pub operation: &'a str,
    /// Request key.
    pub request_key: &'a str,
    /// Instruction and permit, only with money.
    pub statements: Option<(&'a str, &'a str)>,
    /// The present time, in milliseconds.
    pub now_ms: u64,
    /// The answer must be here by then.
    pub deadline_ms: u64,
}

/// The way out. The gate compares a message with its permit before it writes it.
pub trait Gate {
    /// Writes one message and gives what came back by the deadline.
    fn exchange(&mut self, call: &Call<'_>, message: &Message) -> Sent;
}

/// The envelope of a request (§3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    /// The cell.
    pub cell: String,
    /// Its environment.
    pub env: proofs::Env,
    /// The connector.
    pub connector_id: String,
    /// The configuration it was built with.
    pub config_version: String,
    /// One per intention.
    pub request_key: String,
    /// One per request key.
    pub request_number: i64,
    /// The answer must be here by then, in milliseconds.
    pub deadline_ms: u64,
}

/// What a program answers. It has no `Debug`: the content can hold data of a person.
#[derive(Clone)]
pub struct Outcome<A> {
    /// The class.
    pub class: Class,
    /// The detail.
    pub detail: Option<Detail>,
    /// The content.
    pub content: Option<A>,
    /// Reference of the external system.
    pub external_ref: Option<String>,
    /// Code of the external system, as received.
    pub external_code: Option<String>,
    /// Suggested reason of a refusal.
    pub reason: Option<&'static str>,
    /// Earliest time of the next attempt, in milliseconds.
    pub retry_after_ms: Option<u64>,
    /// Whether anything was written to the external system.
    pub written: bool,
    /// Hashes of the two messages and what may be shown of the first.
    pub record: Option<Record>,
    /// The signed statement of the program (§4.2), for a request with money.
    pub statement: Option<String>,
}

impl<A> Outcome<A> {
    pub(crate) fn of(class: Class, detail: Option<Detail>, written: bool) -> Self {
        Self {
            class,
            detail,
            content: None,
            external_ref: None,
            external_code: None,
            reason: None,
            retry_after_ms: None,
            written,
            record: None,
            statement: None,
        }
    }
}

/// The masked record of an exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// SHA-256 of what was sent.
    pub request_hash: [u8; 32],
    /// SHA-256 of what came back.
    pub answer_hash: Option<[u8; 32]>,
    /// The request with every field masked that is not open.
    pub masked: String,
}
