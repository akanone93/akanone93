// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What program and gate hand back about files, messages, credentials and targets. Nothing
//! of it is trusted, and nothing here can carry the value of a credential.

use kit_contract::PersonalText;
use kit_ids::Instant;

use crate::ConnectorHandleLinesRequest;
use crate::outside::Later;
use crate::owners::FileHandler;

/// What the gate says to a change that two people have signed.
pub enum GateAnswer<T> {
    /// Done, with what it reports.
    Done(T),
    /// The change or approval is not validly signed; nothing is changed (`CNX-077`).
    Unsigned,
    /// The test failed, or the address is not registered or private; nothing is changed.
    Refused,
}

/// What the gate reports about a credential. There is no field that could carry a value.
#[derive(Clone)]
pub struct CredentialReport {
    /// Name.
    pub name: String,
    /// Format.
    pub format: String,
    /// Fingerprint.
    pub fingerprint: String,
    /// State in the gate (§3.7).
    pub state: crate::ConnectorCredentialState,
    /// From when it counts.
    pub valid_from: Option<Instant>,
    /// Until when.
    pub expires_at: Option<Instant>,
    /// When the gate tested it.
    pub tested_at: Option<Instant>,
    /// The change that made it.
    pub change_id: Option<String>,
    /// Whether the external system allows a second one beside it.
    pub second_possible: bool,
}

/// A target of file deliveries as it is handed to the gate.
#[derive(Clone)]
pub struct NewTarget {
    /// Name of the owner for it.
    pub target_ref: String,
    /// `sftp` or `webhook`.
    pub way: String,
    /// Host.
    pub host: String,
    /// Port.
    pub port: u32,
    /// Path.
    pub path: Option<String>,
    /// Sign-in name.
    pub sign_in_name: Option<String>,
    /// Registered host key.
    pub host_key_sha256: Option<String>,
    /// The approval that the gate checks.
    pub evidence: String,
}

/// One message as the program has masked it: names, numbers and addresses replaced by dots.
#[derive(Clone)]
pub struct Message {
    /// Whether it was sent; otherwise it was received.
    pub sent: bool,
    /// When.
    pub at: String,
    /// Checksum of the original, which lies in the safety zone.
    pub sha256: String,
    /// Masked body.
    pub body_parts: Vec<String>,
}

/// What the program records about the messages of an attempt (`CNX-080`).
#[derive(Clone, Default)]
pub struct Masking {
    /// Checksum of the request.
    pub request_hash: String,
    /// Checksum of the answer.
    pub answer_hash: String,
    /// The messages, masked.
    pub masked: Vec<Message>,
}

/// A file as the external system lists it. Nothing of it is trusted.
#[derive(Clone)]
pub struct ListedFile {
    /// Name in the folder.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Checksum, where the system gives one.
    pub sha256: Option<String>,
}

/// One line of a file. It has no `Debug`: it can name a person.
#[derive(Clone)]
pub struct ReadLine {
    /// Position, from 1.
    pub line: i64,
    /// Amount in the smallest unit that the line takes away, with its currency.
    pub debit: Option<(u64, String)>,
    /// Amount that it adds.
    pub credit: Option<(u64, String)>,
    /// Fields of the line.
    pub content: Vec<PersonalText>,
    /// Signed statement, where one is needed.
    pub statement: Option<String>,
}

/// A file that the program could read.
#[derive(Clone, Default)]
pub struct ReadFile {
    /// Size of the original in bytes.
    pub size: u64,
    /// Checksum of the original.
    pub sha256: String,
    /// Number of the file.
    pub file_number: i64,
    /// Number of the file before.
    pub previous_number: i64,
    /// Number of lines that the file states.
    pub line_count: i64,
    /// Total of the debits that it states, per currency.
    pub total_debit: Vec<(u64, String)>,
    /// Total of the credits.
    pub total_credit: Vec<(u64, String)>,
    /// Opening balance per currency, where the format has one.
    pub opening: Vec<(i64, String)>,
    /// Closing balance.
    pub closing: Vec<(i64, String)>,
    /// Values that the format lacks and the program has calculated.
    pub calculated: Vec<String>,
    /// The lines.
    pub lines: Vec<ReadLine>,
    /// Lines that cannot be read, with a code.
    pub faults: Vec<(i64, String)>,
}

/// What the reading of a file brought.
#[derive(Clone)]
pub enum FileRead {
    /// Read.
    Read(Box<ReadFile>),
    /// A limit of size, depth or time was exceeded and the process was ended (`CNX-058`).
    TooMuch,
}

/// The part of a module that stores lines. Every [`FileHandler`] with the messages of the
/// contract is one.
pub trait Lines: Send + Sync {
    /// Stores lines; true once they are stored.
    fn store(&self, lines: ConnectorHandleLinesRequest) -> Later<'_, bool>;
}

impl<T> Lines for T
where
    T: FileHandler<Lines = ConnectorHandleLinesRequest>,
{
    fn store(&self, lines: ConnectorHandleLinesRequest) -> Later<'_, bool> {
        Box::pin(async move { self.handle_lines(lines).await.is_ok() })
    }
}
