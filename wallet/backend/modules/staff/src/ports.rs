// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module asks of the parts around it, and what it trusts from the start.

use core::future::Future;

use kit_contract::{Code, SessionToken};
use kit_ids::{CellId, Instant, SessionId, StaffId};

use crate::StaffSignature;

/// What the module trusts from the start. A setting only narrows it.
#[derive(Clone, Debug)]
pub struct Trust {
    /// The cell.
    pub cell: CellId,
    /// The relying party of the security keys.
    pub relying_party: String,
    /// The web origin of the operations portal.
    pub portal: String,
    /// The web origin of the safety console.
    pub console: String,
    /// The models of keys that the release permits.
    pub models: Vec<String>,
}

/// A version of the settings of staff with the two signatures that carried it.
#[derive(Clone, Debug)]
pub struct SettingsVersion {
    /// Its number, which only rises.
    pub number: u64,
    /// Each key with its value.
    pub values: Vec<(String, String)>,
    /// The bytes of the signed content of the kind `config`.
    pub content: Vec<u8>,
    /// The signatures of two different persons over it.
    pub signatures: Vec<StaffSignature>,
}

/// The settings as `configuration` holds them, and when they were last read from it.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// The latest version; none while the institution has changed nothing.
    pub version: Option<SettingsVersion>,
    /// When it was read.
    pub read_at: Instant,
}

/// What a token has to say; the key service signs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenClaims {
    /// The session.
    pub session: SessionId,
    /// The person.
    pub staff: StaffId,
    /// Thumbprint of the key of the browser, without which the token is worth nothing.
    pub browser_key: proofs::Hash,
    /// When it was made.
    pub at: Instant,
}

/// What the certificate of the maker says about a new credential.
#[derive(Clone, Debug)]
pub struct Attested {
    /// The data of the authenticator that the maker's signature covers.
    pub authenticator_data: Vec<u8>,
    /// The public key of the credential, an uncompressed point of P-256.
    pub public_key: Vec<u8>,
    /// The model that the certificate proves.
    pub model: String,
}

/// What the connector of the staff directory reports.
#[derive(Clone, Debug)]
pub enum DirectoryReport {
    /// The person of this entry has left.
    Left(Code),
    /// The person of this entry is suspended.
    Suspended(Code),
    /// A person who is new there.
    NewPerson(Code),
    /// A role that is new there.
    NewRole(Code),
}

/// The parts around the module. Every `None` means: no clear answer, and is refused.
pub trait Outside: Send + Sync {
    /// The settings; nothing if they cannot be read.
    fn settings(&self) -> Option<Loaded>;
    /// The signed `wallet-staff-session` statement of these claims, under the key of this
    /// name, which the module has chosen.
    fn token(
        &self,
        claims: &TokenClaims,
        signer: &str,
    ) -> impl Future<Output = Option<SessionToken>> + Send;
    /// What the certificate of the maker proves for this registration; nothing unless its
    /// signature over the data of the authenticator and this hash holds up to the maker's root.
    fn attested(&self, attestation: &[u8], client_data_hash: &[u8; 32]) -> Option<Attested>;
    /// The reports of the directory that have not been taken yet.
    fn reports(&self) -> Option<Vec<DirectoryReport>>;
    /// The keys that stop orders of the watch name: the thumbprint of a browser or security
    /// key, or the ID of a credential (watch.md). The signatures of the orders are checked by
    /// whoever answers.
    fn stopped(&self) -> Option<Vec<Vec<u8>>>;
    /// Whether the watch can be reached now; no while that is not known (STF-038).
    fn watched(&self) -> bool;
}
