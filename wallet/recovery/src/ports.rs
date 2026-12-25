// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a rebuild needs from around it: the empty engine of the new cell, the keys and the
//! outside systems. None of them is the old cell.

use proofs::{CellId, Keys, Releases};
use wallet_verify::roots::Stamp;

use crate::Fault;
use crate::books::Account;
use crate::changes::Profile;

/// One line of a journal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Posting {
    /// The account.
    pub account: String,
    /// Debit or credit.
    pub debit: bool,
    /// Minor units.
    pub amount: u64,
}

/// One movement as the engine gets it again, with its old ID, time, reference and state.
#[derive(Clone, PartialEq, Eq)]
pub struct Restored {
    /// What makes it count once: the engine stores it one time under this key.
    pub key: String,
    /// The old ID of the movement.
    pub movement: String,
    /// The old ID of the journal.
    pub journal: String,
    /// The reference on the customer's receipt.
    pub reference: String,
    /// The state.
    pub state: String,
    /// The type.
    pub kind: String,
    /// Who made it.
    pub party: String,
    /// When it was made.
    pub created_ms: u64,
    /// The currency of all lines.
    pub currency: String,
    /// The lines.
    pub lines: Vec<Posting>,
}

/// The engine of the new cell.
pub trait Engine {
    /// Opens the accounts that are not there yet, with their old IDs.
    fn open(&self, accounts: &[Account]) -> impl Future<Output = Result<(), Fault>>;

    /// Stores each movement once under its key, all in one transaction. The answer says for
    /// each whether the engine holds it now: the same content again is held, a refusal by a rule
    /// of the engine is not. Other content under a held key is [`Fault::Differs`].
    fn apply(&self, batch: &[Restored]) -> impl Future<Output = Result<Vec<bool>, Fault>>;

    /// Sets the values of persons to what is proven, and puts those with `ask` on the list to be
    /// asked at the next sign-in. The same values again change nothing.
    fn restore(&self, values: &[Profile]) -> impl Future<Output = Result<(), Fault>>;

    /// The keys of everything that it holds.
    fn held(&self) -> impl Future<Output = Result<Vec<String>, Fault>>;

    /// Every account with its balance, credits less debits.
    fn balances(&self) -> impl Future<Output = Result<Vec<Account>, Fault>>;
}

/// What a bank or network says it has received for the institution.
#[derive(Clone, PartialEq, Eq)]
pub struct Received {
    /// Minor units.
    pub amount: u64,
    /// The currency.
    pub currency: String,
    /// The number that the sender named.
    pub to: String,
}

/// Money that the statement of an outside system shows as gone.
#[derive(Clone, PartialEq, Eq)]
pub struct Departure {
    /// The reference of that system, once in its statement.
    pub reference: String,
    /// The movement that it names, if it names one.
    pub movement: Option<String>,
    /// Minor units.
    pub amount: u64,
    /// The currency.
    pub currency: String,
    /// The receiver.
    pub to: String,
    /// The account of the institution through which the money left.
    pub clearing: String,
}

/// The security keys of staff.
pub trait Staff {
    /// Whether this signature over the content is that person's.
    ///
    /// # Errors
    /// [`Fault::Port`] if it cannot be checked now.
    fn signed(&self, staff: &str, content: &[u8], signature: &[u8]) -> Result<bool, Fault>;
}

/// The systems outside: what gates have stored and what banks and networks state.
pub trait Outside {
    /// Everything that the statement of this exit's system shows as gone.
    fn departures(&self, exit: &str) -> impl Future<Output = Result<Vec<Departure>, Fault>>;

    /// The original message about money that came in for this movement: the connector's signed
    /// statement, as the gate stored it.
    fn original(&self, movement: &str) -> impl Future<Output = Result<Option<String>, Fault>>;

    /// The line of the statement of the bank or network with this reference.
    fn received(
        &self,
        connector: &str,
        reference: &str,
    ) -> impl Future<Output = Result<Option<Received>, Fault>>;
}

/// Keys that stay in a key service, and the watch's own copy of the persons' keys.
pub trait Trust {
    /// Opens a proof that was sealed to the proof key.
    ///
    /// # Errors
    /// [`Fault::Port`] if the key service does not answer.
    fn unseal(&self, sealed: &[u8]) -> Result<Vec<u8>, Fault>;

    /// The keys of a person as `(kind, public key)`, from a copy that is not the old cell.
    ///
    /// # Errors
    /// [`Fault::Port`].
    fn person_keys(&self, party: &str) -> Result<Vec<(String, Vec<u8>)>, Fault>;
}

/// The public keys and lists with which proofs are checked.
pub struct Keyring<T> {
    /// The old cell, whose proofs are read.
    pub cell: CellId,
    /// The PIN service and its keys.
    pub pins: (Stamp, Keys),
    /// The connector programs and their keys.
    pub connectors: (Stamp, Keys),
    /// The approved releases of the app.
    pub releases: Releases,
    /// The key service.
    pub trust: T,
}
