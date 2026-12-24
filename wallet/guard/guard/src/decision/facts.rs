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
pub(crate) struct Mandate {
    pub(crate) id: MandateId,
    pub(crate) party: PartyId,
    pub(crate) to_hash: Hash,
    pub(crate) most: Money,
    pub(crate) rhythm: Rhythm,
    pub(crate) times: Option<u32>,
    pub(crate) ends_on: Option<Date>,
    /// Hash of the confirmation with which it was entered.
    pub(crate) evidence: Hash,
    pub(crate) ended: bool,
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
pub(crate) struct CompanyRule {
    pub(crate) party: PartyId,
    /// The name under which a confirmation says that it acts for this company.
    pub(crate) name: Line,
    pub(crate) version: u32,
    pub(crate) steps: Vec<CompanyStep>,
    pub(crate) approvers: Vec<Approver>,
    pub(crate) technical_users: Vec<TechnicalUser>,
}

/// A registered payout account that has not ended.
#[derive(Clone)]
pub(crate) struct Registered {
    pub(crate) id: String,
    /// Hash of the destination in its machine form.
    pub(crate) to_hash: Hash,
    pub(crate) owner: Owner,
    pub(crate) usable_from: Instant,
    pub(crate) cap_day: Money,
}

/// What a person has decided about debits without a mandate.
#[derive(Clone)]
pub(crate) struct DebitWill {
    /// The person has switched them off.
    pub(crate) off: bool,
    /// Hashes of the blocked payees.
    pub(crate) blocked: BTreeSet<String>,
    /// Hashes of the numbers under which networks know the accounts of this person.
    pub(crate) accounts: BTreeSet<String>,
}

/// Everything that the registers say about one instruction and its evidence at one moment.
pub(crate) struct Registers {
    /// Rises with every change of a register. The decision counts only while it is still the same.
    pub(crate) version: i64,
    pub(crate) keys: KnownKeys,
    pub(crate) releases: Releases,
    pub(crate) staff: StaffList,
    /// Until when a quiet period lasts, by person.
    pub(crate) quiet: BTreeMap<String, Instant>,
    pub(crate) stops: Stops,
    pub(crate) mandate: Option<Mandate>,
    pub(crate) rule: Option<CompanyRule>,
    pub(crate) destination: Option<Registered>,
    pub(crate) labels: Labels,
    /// Nothing if the guard was never told: then a debit without a mandate is refused.
    pub(crate) debits: Option<DebitWill>,
    pub(crate) policy: Policy,
}
