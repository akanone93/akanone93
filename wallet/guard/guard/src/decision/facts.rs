// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the registers of the guard say about one instruction. The decision gets them as facts and
//! reads nothing itself.

use std::collections::{BTreeMap, BTreeSet};

use proofs::{Date, Hash, Instant, Line, MandateId, Money, Owner, PartyId, Releases, Rhythm};

use super::payee::Labels;
use super::stops::Stops;
use crate::people::KnownKeys;
use crate::policy::Policy;
use crate::staff::StaffList;

/// A mandate of the register (`modules/guard.md` §2.3).
#[derive(Clone)]
pub struct Mandate {
    /// ID.
    pub id: MandateId,
    /// Who has given it.
    pub party: PartyId,
    /// Hash of the destination that it allows.
    pub to_hash: Hash,
    /// The highest amount of one execution.
    pub most: Money,
    /// How often it may be used.
    pub rhythm: Rhythm,
    /// The highest number of executions.
    pub times: Option<u32>,
    /// The last day.
    pub ends_on: Option<Date>,
    /// Hash of the confirmation with which it was entered.
    pub evidence: Hash,
    /// It was ended.
    pub ended: bool,
}

/// One step of a company rule.
#[derive(Clone, PartialEq, Eq)]
pub struct CompanyStep {
    /// The amount up to which it counts.
    pub up_to: Money,
    /// The group that approves.
    pub group: String,
    /// How many different approvers of the group are needed.
    pub approvers: u32,
}

/// An approver of a company with the keys of the register that count for the company.
#[derive(Clone, PartialEq, Eq)]
pub struct Approver {
    /// The person.
    pub party: PartyId,
    /// The group.
    pub group: String,
    /// Thumbprints of the keys.
    pub keys: BTreeSet<String>,
}

/// Software of a company that may pay without a person.
#[derive(Clone, PartialEq, Eq)]
pub struct TechnicalUser {
    /// ID.
    pub id: String,
    /// Its payment key, an uncompressed point of P-256.
    pub public_key: Vec<u8>,
    /// Hashes of the destinations that the administrators have confirmed.
    pub destinations: BTreeSet<String>,
    /// The highest amount of a day.
    pub daily: Money,
}

/// The rule of a company in the version that acts. Whoever has ended is no longer in it, but the
/// number of approvers that a step asks for stays.
#[derive(Clone, PartialEq, Eq)]
pub struct CompanyRule {
    /// The company.
    pub party: PartyId,
    /// The name under which a confirmation says that it acts for this company.
    pub name: Line,
    /// The version that acts.
    pub version: u32,
    /// The steps by amount.
    pub steps: Vec<CompanyStep>,
    /// Who may approve.
    pub approvers: Vec<Approver>,
    /// Software that may pay.
    pub technical_users: Vec<TechnicalUser>,
}

/// A registered payout account that has not ended.
#[derive(Clone)]
pub struct Registered {
    /// ID.
    pub id: String,
    /// Hash of the destination in its machine form.
    pub to_hash: Hash,
    /// Whose account it is.
    pub owner: Owner,
    /// From when on it may be used.
    pub usable_from: Instant,
    /// The highest amount of 24 h.
    pub cap_day: Money,
}

/// What a person has decided about debits without a mandate.
#[derive(Clone)]
pub struct DebitWill {
    /// The person has switched them off.
    pub off: bool,
    /// Hashes of the blocked payees.
    pub blocked: BTreeSet<String>,
    /// Hashes of the numbers under which networks know the accounts of this person.
    pub accounts: BTreeSet<String>,
}

/// Everything that the registers say about one instruction and its evidence at one moment.
pub struct Registers {
    /// Rises with every change of a register. The decision counts only while it is still the same.
    pub version: i64,
    /// Keys of persons.
    pub keys: KnownKeys,
    /// The approved releases.
    pub releases: Releases,
    /// Keys and rights of the staff.
    pub staff: StaffList,
    /// Until when a quiet period lasts, by person.
    pub quiet: BTreeMap<String, Instant>,
    /// Orders of the watch.
    pub stops: Stops,
    /// The mandate that the request names.
    pub mandate: Option<Mandate>,
    /// The rule of the company that pays.
    pub rule: Option<CompanyRule>,
    /// The registered account of this destination.
    pub destination: Option<Registered>,
    /// What people see of destinations.
    pub labels: Labels,
    /// Nothing if the guard was never told: then a debit without a mandate is refused.
    pub debits: Option<DebitWill>,
    /// The policy that acts.
    pub policy: Policy,
}
