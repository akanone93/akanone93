// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs of others. Other modules are reached only through these traits; one
//! set of them is given for each environment, so that a trial can never reach live data.

use core::fmt;
use core::future::Future;
use core::pin::Pin;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::departure::Departure;
use kit_contract::shared::queue::QueueItem;
use kit_ids::CellId;
use kit_ids::{MigrationRunId, PartyId};
use kit_money::{Instant, Money};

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

/// What the old system says when it stops a customer.
#[derive(Debug, Clone, Default)]
pub struct Standing {
    /// All money of the customer there, pending payments included, for each currency.
    pub balances: Vec<Money>,
    /// The part of it that payments still pending may take (MIG-064).
    pub pending: Vec<Money>,
}

/// One movement of the new system, for the old one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movement {
    /// Reference of the movement.
    pub reference: String,
    /// Signed amount.
    pub amount: Money,
}

/// The old system, reached through a connector. Every call has one effect however often it
/// is made, and answers or fails within the time of a switch (MIG-063).
pub trait OldSystem: Send + Sync {
    /// Stops payments of the customer there and gives what the customer has.
    fn stop(&self, party: PartyId) -> Work<'_, Standing>;
    /// Lets the old system lead again.
    fn release(&self, party: PartyId) -> Work<'_, ()>;
    /// The old app shows the way to the new one and refuses payments (MIG-065).
    fn moved(&self, party: PartyId) -> Work<'_, ()>;
    /// Takes the movements since the switch; done means the old system confirms them.
    fn deliver<'a>(&'a self, party: PartyId, movements: &'a [Movement]) -> Work<'a, ()>;
}

/// What the new system does for one customer.
pub trait NewSystem: Send + Sync {
    /// MIG-061: the telephone number and a known secret or an identity document are proven,
    /// the device is registered anew and a new PIN is set.
    fn first_sign_in(&self, party: PartyId) -> Work<'_, bool>;
    /// All money of the customer here, for each currency.
    fn balances(&self, party: PartyId) -> Work<'_, Vec<Money>>;
    /// Holds what is still pending in the old system, until its outcome is known.
    fn hold_pending<'a>(&'a self, party: PartyId, pending: &'a [Money]) -> Work<'a, ()>;
    /// Releases those holds, of a switch that did not happen.
    fn release_pending(&self, party: PartyId) -> Work<'_, ()>;
    /// Whether payments of this customer are accepted here.
    fn accept_payments(&self, party: PartyId, accept: bool) -> Work<'_, ()>;
    /// The movements since this time.
    fn movements_since(&self, party: PartyId, since: Instant) -> Work<'_, Vec<Movement>>;
    /// Announces the end of the old app by message and in both apps (MIG-068).
    fn announce_end(&self, end: Instant) -> Work<'_, ()>;
}

/// What the module needs besides the owners of each environment.
#[derive(Clone)]
pub struct Ports {
    /// The queues of staff.
    pub desk: Arc<dyn Desk>,
    /// The old system of the institution.
    pub old: Arc<dyn OldSystem>,
    /// The new system, for one customer.
    pub new: Arc<dyn NewSystem>,
    /// What the launch in waves reads and sends.
    pub launch: Arc<dyn Launch>,
    /// What the change of mode and leaving need.
    pub departure: Arc<dyn Departure>,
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
    /// `migration.wayBackPeriod` in days.
    fn way_back_days(&self) -> u32;
    /// `migration.endNotice` in days.
    fn end_notice_days(&self) -> u32;
    /// The end date of the old app, when the institution has set one.
    fn old_app_end(&self) -> Option<Instant>;
    /// `migration.exportDeadline` in days.
    fn export_deadline_days(&self) -> u32 {
        30
    }
    /// The X25519 public key of the institution, for which a full export is sealed. Without
    /// one nothing is exported.
    fn export_recipient(&self) -> Option<[u8; 32]> {
        None
    }
    /// `migration.historyMonths`.
    fn history_months(&self) -> u32;
    /// The institution that this module serves. Unknown means nobody decides on waves.
    fn institution(&self) -> Option<CellId> {
        None
    }
    /// The roles of this member of staff, as `staff` gives them; unknown is none.
    fn roles(&self, _staff: &str) -> Vec<String> {
        Vec::new()
    }
    /// `migration.waves`: shortest days of a wave; never below half of the table of §15.
    fn wave_days(&self, wave: u8) -> u32 {
        [14, 14, 7, 7, 14, 14, 30]
            .get(usize::from(wave.saturating_sub(1)))
            .copied()
            .unwrap_or(30)
    }
    /// `migration.stopLimits`: never weaker than the table of §15.
    fn stop_limits(&self) -> Limits {
        Limits::default()
    }
    /// `migration.hypercarePeriod` in days.
    fn hypercare_days(&self) -> u32 {
        30
    }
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

/// The stop limits of the watched figures, in parts of a million.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Lowest success rate.
    pub success_min_ppm: u32,
    /// Highest crash rate, from wave 2.
    pub crash_max_ppm: u32,
    /// Most complaints of a customer in 7 days, from wave 3.
    pub complaints_max_ppm: u32,
    /// Most support cases of an active customer in a day, from wave 4.
    pub support_max_ppm: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            success_min_ppm: 970_000,
            crash_max_ppm: 10_000,
            complaints_max_ppm: 5_000,
            support_max_ppm: 80_000,
        }
    }
}

/// The watched figures of `reporting` as they are now; `None` is not known.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Figures {
    /// Open money differences.
    pub money_differences: Option<u32>,
    /// Open incidents of high severity.
    pub high_incidents: Option<u32>,
    /// Success rate of payments.
    pub success_ppm: Option<u32>,
    /// Crash rate of the app.
    pub crash_ppm: Option<u32>,
    /// Complaints for each customer in 7 days.
    pub complaints_ppm: Option<u32>,
    /// Support cases for each active customer in a day.
    pub support_ppm: Option<u32>,
}

/// The named group of a party for the first two waves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cohort {
    /// Staff of the institution.
    Staff,
    /// A friend whom staff invited.
    Friend,
    /// Everybody else.
    Other,
}

/// What `party` knows about one customer of the waves.
#[derive(Debug, Clone)]
pub struct Member {
    /// The customer.
    pub party: PartyId,
    /// Code of the region.
    pub region: String,
    /// The named group.
    pub cohort: Cohort,
}

/// The notice about the move (MIG-076). It has no field for a text or a link: the words are a
/// template of `messages` that asks for no PIN, password or code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// The customer.
    pub party: PartyId,
    /// The wave.
    pub wave: u8,
    /// Shows in the app of the institution that the notice is its own.
    pub check_code: String,
}

/// The daily report after the last wave (MIG-075), for the deciding roles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The day, as `YYYY-MM-DD`.
    pub day: String,
    /// The figures of that day.
    pub figures: Figures,
}

/// What the launch in waves needs from other parts. A repeat of a call has one effect.
pub trait Launch: Send + Sync {
    /// The watched figures now.
    fn figures(&self) -> Work<'_, Figures>;
    /// Region and group of these parties; one that is not known is left out.
    fn members<'a>(&'a self, parties: &'a [PartyId]) -> Work<'a, Vec<Member>>;
    /// Sends the notices by the plan.
    fn invite<'a>(&'a self, notices: &'a [Notice]) -> Work<'a, ()>;
    /// Tells the deciding roles that a stop limit was passed.
    fn alert<'a>(&'a self, wave: u8, figure: &'a str) -> Work<'a, ()>;
    /// Shows the deciding roles the report of a day.
    fn report<'a>(&'a self, report: &'a Report) -> Work<'a, ()>;
}
