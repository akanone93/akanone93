// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs of others. Other modules are reached only through these traits; one
//! set of them is given for each environment, so that a trial can never reach live data.

use core::fmt;
use core::future::Future;
use core::pin::Pin;
use std::collections::BTreeMap;
use std::sync::Arc;

use kit_contract::shared::queue::QueueItem;
use kit_ids::{MigrationRunId, PartyId};
use kit_money::Money;

/// What a call of another module gives.
pub type Work<'a, T> = Pin<Box<dyn Future<Output = Result<T, PortError>> + Send + 'a>>;

/// Why another module did not do it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortError {
    /// It refused and changed nothing; the reason is a code of small letters.
    Refused(&'static str),
    /// Whether it did it is not known. The same key is sent again.
    Unknown,
}

/// An object for its owner module. The same key has one effect.
pub struct Object {
    /// Key of the effect.
    pub key: String,
    /// Object type of the template.
    pub object_type: &'static str,
    /// Checked values; a reference holds the ID of the object that it names.
    pub fields: BTreeMap<&'static str, String>,
    /// False: created, but not used before the customer confirms or has switched.
    pub active: bool,
}

/// What a person or organisation is looked up by.
pub struct Person {
    /// Kind and number of the identity.
    pub identity_number: String,
    /// Telephone number.
    pub telephone: String,
    /// Name in small letters.
    pub name: String,
    /// Date of birth.
    pub birth_date: String,
}

/// An existing party and what of it agrees.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each attribute agrees or does not"
)]
#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    /// The party.
    pub party: PartyId,
    /// The identity number agrees.
    pub identity_number: bool,
    /// The party is in use; only then it is linked without staff.
    pub active: bool,
    /// The party is active and holds the telephone number.
    pub telephone: bool,
    /// The name agrees.
    pub name: bool,
    /// The date of birth agrees.
    pub birth_date: bool,
}

/// An opening balance: one journal, debit 1200 and credit the account of the wallet with
/// `balance`, posted through `ledger.PostAll`, and a hold of `held`.
pub struct Opening {
    /// Key of the effect; the same for a wallet in every run.
    pub key: String,
    /// The wallet.
    pub wallet: String,
    /// Available plus held.
    pub balance: Money,
    /// The held part.
    pub held: Money,
}

macro_rules! hidden {
    ($($name:ident),+) => {
        $(
            impl fmt::Debug for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.debug_struct(stringify!($name)).finish_non_exhaustive()
                }
            }
        )+
    };
}
hidden!(Object, Person, Opening);

/// The queue `migration_exceptions` of staff. Both calls take the same item any number of
/// times with one effect.
pub trait Desk: Send + Sync {
    /// Puts an item into the queue.
    fn put<'a>(&'a self, item: &'a QueueItem) -> Work<'a, ()>;
    /// Takes an item back that is not needed any more.
    fn withdraw<'a>(&'a self, id: &'a str) -> Work<'a, ()>;
}

/// What the module needs besides the owners of each environment.
#[derive(Clone)]
pub struct Ports {
    /// The queues of staff.
    pub desk: Arc<dyn Desk>,
}

impl fmt::Debug for Ports {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ports(..)")
    }
}

/// The owner modules of one environment.
pub trait Owners: Send + Sync {
    /// The parties that agree with each person, in the order of the persons.
    fn candidates<'a>(&'a self, persons: &'a [Person]) -> Work<'a, Vec<Vec<Candidate>>>;
    /// Creates an object through the operation of its owner; gives its ID.
    fn create<'a>(&'a self, object: &'a Object) -> Work<'a, String>;
    /// Changes an object that was taken over, in an approved update run.
    fn update<'a>(&'a self, target: &'a str, object: &'a Object) -> Work<'a, ()>;
    /// Whether the destination of a payee, schedule or biller passes its check.
    fn destination_passes<'a>(&'a self, kind: &'a str, destination: &'a str) -> Work<'a, bool>;
    /// Sets a level through `onboarding` with the evidence.
    fn set_level<'a>(&'a self, party: &'a str, level: u8, evidence: &'a str) -> Work<'a, ()>;
    /// Posts opening balances; one result for each, in order.
    fn post_openings<'a>(&'a self, batch: &'a [Opening])
    -> Work<'a, Vec<Result<(), &'static str>>>;
    /// Whether a customer of one of these objects has moved money (MIG-053).
    fn moved<'a>(&'a self, targets: &'a [String]) -> Work<'a, bool>;
    /// Closes these objects to movements, all or none; refused when a customer has moved
    /// money. A repeat is the same.
    fn close_for_rollback<'a>(&'a self, targets: &'a [String]) -> Work<'a, ()>;
    /// Reverses opening balances by journals and releases their holds; one effect for each
    /// key, one result for each, in order.
    fn reverse_openings<'a>(
        &'a self,
        batch: &'a [Opening],
    ) -> Work<'a, Vec<Result<(), &'static str>>>;
    /// Closes or erases a created object under the retention rules; one effect for a key.
    fn remove<'a>(&'a self, object_type: &'a str, target: &'a str, key: &'a str) -> Work<'a, ()>;
    /// The safeguarded money confirmed for a run, for each currency.
    fn safeguarded(&self, run: MigrationRunId) -> Work<'_, Vec<Money>>;
    /// What of account 1200 is not yet cleared by the transfer of the safeguarded money.
    fn uncleared(&self, run: MigrationRunId) -> Work<'_, Vec<Money>>;
}

/// The settings of the institution (§9) and the limits of a run.
pub trait Settings: Send + Sync {
    /// `migration.oldCodeLifetime` in days.
    fn old_code_lifetime_days(&self) -> u32;
    /// `migration.fileRetention` in days.
    fn file_retention_days(&self) -> u32;
    /// Largest file that is taken, in bytes.
    fn max_file_bytes(&self) -> u64;
    /// Lines of one committed batch.
    fn batch(&self) -> u32;
    /// `migration.batchAttempts`.
    fn batch_attempts(&self) -> u32;
    /// Batches of one run in one pass of the driver (MIG-052).
    fn batches_per_pass(&self) -> u32;
    /// Whether the payments of live customers leave room for another batch (MIG-052).
    fn room(&self) -> bool;
    /// `migration.historyMonths`.
    fn history_months(&self) -> u32;
}

/// The owners of each environment. One that is not given is off.
#[derive(Clone, Default)]
pub struct Environments {
    /// Of `test`.
    pub test: Option<Arc<dyn Owners>>,
    /// Of `live_copy`: a closed copy, without outside connections (MIG-006).
    pub live_copy: Option<Arc<dyn Owners>>,
    /// Of `live`.
    pub live: Option<Arc<dyn Owners>>,
}

impl fmt::Debug for Environments {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Environments(..)")
    }
}

impl Environments {
    /// A trial never reaches live data: an environment that is given the owners of `live`
    /// is off (MIG-006).
    #[must_use]
    pub(crate) fn apart(mut self) -> Self {
        let live = self.live.clone();
        let is_live = |other: &Option<Arc<dyn Owners>>| {
            let same = |(a, b): (&Arc<dyn Owners>, &Arc<dyn Owners>)| {
                core::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b))
            };
            other.as_ref().zip(live.as_ref()).is_some_and(same)
        };
        if is_live(&self.test) {
            self.test = None;
        }
        if is_live(&self.live_copy) {
            self.live_copy = None;
        }
        self
    }

    /// The owners of the environment with this code.
    #[must_use]
    pub fn of(&self, environment: &str) -> Option<&Arc<dyn Owners>> {
        match environment {
            "test" => self.test.as_ref(),
            "live_copy" => self.live_copy.as_ref(),
            "live" => self.live.as_ref(),
            _ => None,
        }
    }
}
