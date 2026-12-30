// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The gate of one external system (`modules/guard.md` §4.7). It alone holds the credential of the
//! system. It reads amount, currency, destination and reference in the finished message, compares
//! them with instruction and permit, counts, obeys stop orders, sends the bytes that it has checked
//! to the one registered address, and signs what went out and came in.
//!
//! What a system is stands in its registration, signed by two staff; no code is for one system.

mod gate;
mod json;
mod lines;
mod reading;
mod register;
mod staff;
mod wire;
mod xml;

use core::future::Future;

use proofs::{CellId, Env, Instant, Keys, Text, Tolerance};

pub use gate::Gate;
pub use register::digest;

/// The schema of the gate, in its order.
pub const MIGRATIONS: &[(&str, &str)] =
    &[("0001_gate", include_str!("../migrations/0001_gate.sql"))];

/// Another part as this gate knows it.
#[derive(Clone)]
pub struct Part {
    /// Its identity.
    pub identity: String,
    /// The keys with which it signs.
    pub keys: Keys,
}

/// A security key of one person of the staff who may sign a registration.
#[derive(Clone)]
pub struct Approver {
    /// The person.
    pub staff: String,
    /// The credential of the security key.
    pub credential: Vec<u8>,
    /// Its public key, an uncompressed point of P-256.
    pub public: Vec<u8>,
}

/// The places at which staff sign.
#[derive(Clone)]
pub struct Origins {
    /// Address of the operations portal.
    pub portal: String,
    /// Address of the safety console.
    pub console: String,
    /// The name for which the security keys were made.
    pub relying_party: String,
}

/// What the installation says about this gate. Nothing of it comes from a connector program.
#[derive(Clone)]
pub struct Installation {
    /// The cell.
    pub cell: CellId,
    /// Its environment.
    pub env: Env,
    /// The identity of this gate.
    pub identity: String,
    /// The external system for which it sends.
    pub system: Text,
    /// How far the clock of another part may be ahead.
    pub tolerance: Tolerance,
    /// The part that signs instructions.
    pub engine: Part,
    /// The guard, which signs permits.
    pub guard: Part,
    /// The watch, which signs stop orders.
    pub watch: Part,
    /// The identity of the connector program.
    pub connector: String,
    /// The name of the connector program as a stop order names it.
    pub connector_part: Text,
    /// Who may sign a registration.
    pub approvers: Vec<Approver>,
    /// Where they sign.
    pub origins: Origins,
}

/// The signature of one person of the staff with a security key (`contracts/proofs.md` §4).
#[derive(Clone)]
pub struct StaffSignature {
    /// The exact content that was signed.
    pub content: String,
    /// The 32 bytes of the ceremony.
    pub nonce: [u8; 32],
    /// The credential that signed.
    pub credential: Vec<u8>,
    /// What the authenticator says.
    pub authenticator_data: Vec<u8>,
    /// What the browser says, with the web origin.
    pub client_data_json: Vec<u8>,
    /// The signature in the form of WebAuthn.
    pub signature: Vec<u8>,
}

/// What a connector program hands over. Nothing in it is believed.
#[derive(Clone)]
pub struct Message {
    /// The registered operation.
    pub operation: String,
    /// The method, which must be the registered one.
    pub method: String,
    /// The path, which must be the registered one.
    pub path: String,
    /// Headers with registered names.
    pub headers: Vec<(String, String)>,
    /// The finished message. These bytes are checked and these are sent.
    pub body: Vec<u8>,
}

/// Instruction and permit for one payment; one for each line of a file, in its order.
#[derive(Clone)]
pub struct Proof {
    /// The signed instruction of the engine.
    pub instruction: String,
    /// The signed permit of the guard.
    pub permit: String,
}

/// What the external system answered.
#[derive(Clone, PartialEq, Eq)]
pub struct Reply {
    /// The code of the answer.
    pub code: u16,
    /// Its headers.
    pub headers: Vec<(String, String)>,
    /// Its bytes.
    pub body: Vec<u8>,
}

/// What the gate answers after it has sent.
#[derive(Clone)]
pub struct Answer {
    /// The reply; none where nothing that can be passed on came. The outcome is then unknown.
    pub reply: Option<Reply>,
    /// One signed gate statement for each payment.
    pub statements: Vec<String>,
}

/// The credential of the external system. It is in no log and no answer.
pub struct Secret(Vec<u8>);

impl Secret {
    /// Takes the bytes of a credential.
    #[must_use]
    pub const fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// The bytes, for the one place that sends them.
    #[must_use]
    pub fn expose(&self) -> &[u8] {
        &self.0
    }

    fn stands_in(&self, bytes: &[u8]) -> bool {
        !self.0.is_empty() && bytes.windows(self.0.len()).any(|part| part == self.0)
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.fill(0);
        core::hint::black_box(&self.0);
    }
}

/// One request to the external system.
pub struct Outbound<'a> {
    /// The registered address.
    pub address: &'a str,
    /// The registered method.
    pub method: &'a str,
    /// The registered path.
    pub path: &'a str,
    /// Headers with registered names.
    pub headers: &'a [(String, String)],
    /// The registered header in which the credential goes.
    pub credential_header: &'a str,
    /// The credential.
    pub credential: &'a Secret,
    /// The bytes that were checked.
    pub body: &'a [u8],
}

/// The connection to the outside.
pub trait Transport: Send + Sync {
    /// Sends exactly once to exactly this address, follows no redirect and repeats nothing.
    /// Nothing where no answer came.
    fn send(&self, request: Outbound<'_>) -> impl Future<Output = Option<Reply>> + Send;
}

/// The key service of the gate, in the partition of the guard.
pub trait KeyService: Send + Sync {
    /// The ID of the signing key.
    fn key_id(&self) -> &Text;
    /// The ES256 signature of these bytes.
    fn sign(&self, bytes: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send;
    /// These bytes sealed so that only the watch opens them.
    fn seal_for_watch(&self, clear: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send;
    /// The credential of the system.
    fn credential(&self, system: &Text) -> impl Future<Output = Option<Secret>> + Send;
}

/// The time of the instance.
pub trait Clock: Send + Sync {
    /// The present moment.
    fn now(&self) -> Instant;
}

/// Why nothing was sent, or why the outcome cannot be told. It names no content.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The caller may not ask this.
    NotAllowed,
    /// Operation, method, path or header is not registered, or there is no valid registration.
    NotRegistered,
    /// The message is not exactly of the registered form.
    Message,
    /// Instruction, permit and message do not fit each other (`PERMIT_INVALID`).
    PermitInvalid,
    /// The permit was used before.
    AlreadyUsed,
    /// It was or may have been sent; nobody can tell. It is never sent again by itself.
    OutcomeUnknown,
    /// A stop order applies.
    Stopped,
    /// Above the registered number or amount of a minute.
    Rate,
    /// The gate cannot work now; nothing was sent.
    Unavailable,
}

impl Refusal {
    /// A sign that another part may be taken over.
    const fn is_alarm(self) -> bool {
        matches!(
            self,
            Self::NotAllowed
                | Self::NotRegistered
                | Self::Message
                | Self::PermitInvalid
                | Self::AlreadyUsed
        )
    }

    const fn reason(self) -> &'static str {
        match self {
            Self::NotAllowed => "NOT_ALLOWED",
            Self::NotRegistered => "NOT_REGISTERED",
            Self::Message => "MESSAGE_REFUSED",
            Self::PermitInvalid => "PERMIT_INVALID",
            Self::AlreadyUsed => "ALREADY_USED",
            Self::OutcomeUnknown => "OUTCOME_UNKNOWN",
            Self::Stopped => "STOPPED",
            Self::Rate => "RATE",
            Self::Unavailable => "UNAVAILABLE",
        }
    }
}

impl core::fmt::Display for Refusal {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.write_str(self.reason())
    }
}

impl core::error::Error for Refusal {}
