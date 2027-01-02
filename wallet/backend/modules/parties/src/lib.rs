// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons, organisations, roles, relations and the personal data of each party, which only
//! this module keeps.
//!
//! Other modules see [`PartyApi`], its types and [`PartyError`]. Trait, types and the table
//! of operations are generated from `docs/modules/parties.md` and
//! `proto/wallet/v1/parties.proto`.

mod api;
mod care;
mod comparing;
mod contacts;
mod helpers;
mod history;
mod interface;
pub mod keys;
mod lookup;
mod matching;
mod merge;
mod module;
mod normal;
mod organisations;
mod phones;
mod private;
mod queries;
mod reading;
mod reading_data;
mod register;
mod registry;
mod relations;
mod rights;
mod seal;
mod update;
mod update_texts;
mod upkeep;

pub use interface::*;
pub use module::{Fault, Outbox, Parties, PhoneProofs, Settings};

use kit_contract::Code;
use kit_db::Migration;
use kit_errors::codes::parties::Parties as Codes;
use kit_ids::Instant;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_db::module!(
    /// The storage of the module, to which its events belong.
    pub Storage = "party"
);

kit_events::published!(PartyEvent: source = "parties", module = crate::Storage, subscribers = [
    "risk" => [
        "party.changed.v1",
        "party.phoneChanged.v1",
        "party.levelChanged.v1",
        "party.relationAdded.v1",
        "party.relationEnded.v1",
        "party.merged.v1",
    ],
    "accounts" => ["party.relationEnded.v1"],
    "reporting" => [
        "party.created.v1",
        "party.levelChanged.v1",
        "party.statusChanged.v1",
    ],
    "business" => ["party.relationEnded.v1", "party.statusChanged.v1"],
    "agents" => ["party.statusChanged.v1"],
    "cards" => ["party.statusChanged.v1"],
    "insights" => ["party.statusChanged.v1", "party.erased.v1"],
    "lending" => ["party.statusChanged.v1"],
    "marketplace" => ["party.statusChanged.v1"],
    "merchants" => ["party.relationEnded.v1", "party.statusChanged.v1"],
    "payments" => ["party.statusChanged.v1"],
    "savings" => ["party.relationEnded.v1", "party.statusChanged.v1"],
    "messages" => [
        "party.relationAdded.v1",
        "party.relationEnded.v1","party.phoneChanged.v1", "party.levelChanged.v1", "party.statusChanged.v1"],
]);

/// Writes the events of the module into the outbox of its schema.
pub struct EventOutbox;

impl Outbox for EventOutbox {
    fn write<'t>(
        &'t self,
        tx: &'t mut kit_db::Tx<'_>,
        subject: String,
        event: PartyEvent,
    ) -> kit_db::Work<'t, (), kit_db::DbError> {
        Box::pin(async move {
            kit_events::write(tx, subject, &event).await?;
            Ok(())
        })
    }
}

/// The reason for which a personal value is opened inside this module: to seal or hash it.
struct Stored;

impl kit_class::Purpose for Stored {
    fn name(&self) -> &'static str {
        "party.store"
    }
}

macro_rules! migration {
    ($number:literal, $name:literal) => {
        Migration::new(
            $number,
            $name,
            include_str!(concat!("../../../migrations/", $name, ".sql")),
        )
    };
}

/// The schema of the module.
pub const MIGRATIONS: &[Migration] = &[
    migration!(90, "0090_party"),
    migration!(91, "0091_party_functions"),
    migration!(92, "0092_party_phones"),
    migration!(93, "0093_party_merge"),
    migration!(94, "0094_party_reading"),
    migration!(95, "0095_party_changes"),
    migration!(96, "0096_party_relations"),
    migration!(97, "0097_party_organisations"),
    migration!(98, "0098_party_private"),
    migration!(99, "0099_party_kit_rights"),
    migration!(431, "0431_party_death_reversal"),
    migration!(461, "0461_party_care"),
    migration!(503, "0503_party_proof_time"),
    migration!(508, "0508_party_helper"),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

kit_contract::module_errors! {
    /// Why the parties refuse. Nothing is stored when they do, except the number claim that
    /// `NumberInUse` opens.
    pub enum PartyError(Codes) {
        /// The party is unknown or erased.
        PartyNotFound = PARTY_NOT_FOUND, NotFound, No;
        /// A value has a wrong format or range.
        FieldInvalid { field: Code } = FIELD_INVALID, InvalidArgument, No;
        /// The change is not one of the states, or the state does not allow the action.
        StateNotAllowed = STATE_NOT_ALLOWED, FailedPrecondition, NewIntention;
        /// The level is set by a caller that may not set it.
        CallerNotAllowed = CALLER_NOT_ALLOWED, PermissionDenied, No;
        /// A partial name, or no date of birth.
        SearchTooBroad = SEARCH_TOO_BROAD, InvalidArgument, No;
        /// The data key cannot be unwrapped.
        KeyServiceUnavailable = KEY_SERVICE_UNAVAILABLE, Unavailable, After(core::time::Duration::from_secs(5));
        /// The state or a legal hold keeps the party from being erased.
        ErasureNotAllowed = ERASURE_NOT_ALLOWED, FailedPrecondition, No;
        /// The number belongs to another party.
        NumberInUse = NUMBER_IN_USE, AlreadyExists, No;
        /// A change of number is open already.
        ChangeAlreadyOpen { effective_at: Option<Instant> } = CHANGE_ALREADY_OPEN, FailedPrecondition, No;
        /// The identity number is held by another party, whose ID is not told.
        IdentityAlreadyRegistered = IDENTITY_ALREADY_REGISTERED, AlreadyExists, No;
        /// An open duplicate case blocks the level.
        DuplicateUnderReview = DUPLICATE_UNDER_REVIEW, FailedPrecondition, NewIntention;
        /// The same person proposes and approves.
        SecondPersonRequired = SECOND_PERSON_REQUIRED, PermissionDenied, No;
        /// The field or the purpose is not registered for the caller.
        FieldNotPermitted = FIELD_NOT_PERMITTED, PermissionDenied, No;
        /// The daily limit of full views is reached.
        RevealLimitReached = REVEAL_LIMIT_REACHED, ResourceExhausted, No;
        /// A customer changes a verified field.
        VerifiedFieldLocked = VERIFIED_FIELD_LOCKED, FailedPrecondition, No;
        /// The relation would be to itself, double or a cycle.
        RelationNotValid = RELATION_NOT_VALID, FailedPrecondition, No;
        /// There is no consent to match contacts.
        ContactMatchingNotAllowed = CONTACT_MATCHING_NOT_ALLOWED, PermissionDenied, No;
        /// The limit of numbers for a call or a day is reached.
        ContactMatchingLimit = CONTACT_MATCHING_LIMIT, ResourceExhausted, No;
        /// No active relation gives the right.
        NoRightToAct = NO_RIGHT_TO_ACT, PermissionDenied, No;
        /// The number or the evidence is not proven.
        ProofMissing = PROOF_MISSING, FailedPrecondition, NewIntention;
        /// The outside account or text is deleted, erased or unknown.
        PrivateValueNotFound = PRIVATE_VALUE_NOT_FOUND, NotFound, No;
    }
}

/// The checks that every implementation of [`PartyApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, PartyError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, PartyError>(bench, OPERATIONS, CASES, &[]).await
    }
}
