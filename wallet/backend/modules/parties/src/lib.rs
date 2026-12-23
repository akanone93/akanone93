// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons, organisations, roles, relations and the personal data of each party, which only
//! this module keeps.
//!
//! Other modules see [`PartyApi`], its types and [`PartyError`]. Trait, types and the table
//! of operations are generated from `docs/modules/parties.md` and
//! `proto/wallet/v1/parties.proto`.

mod interface;

pub use interface::*;

use kit_contract::Code;
use kit_errors::codes::parties::Parties;
use kit_ids::Instant;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the parties refuse. Nothing is stored when they do, except the number claim that
    /// `NumberInUse` opens.
    pub enum PartyError(Parties) {
        /// The party is unknown or erased.
        PartyNotFound = PARTY_NOT_FOUND;
        /// A value has a wrong format or range.
        FieldInvalid { field: Code } = FIELD_INVALID;
        /// The change is not one of the states, or the state does not allow the action.
        StateNotAllowed = STATE_NOT_ALLOWED;
        /// The level is set by a caller that may not set it.
        CallerNotAllowed = CALLER_NOT_ALLOWED;
        /// A partial name, or no date of birth.
        SearchTooBroad = SEARCH_TOO_BROAD;
        /// The data key cannot be unwrapped.
        KeyServiceUnavailable = KEY_SERVICE_UNAVAILABLE;
        /// The state or a legal hold keeps the party from being erased.
        ErasureNotAllowed = ERASURE_NOT_ALLOWED;
        /// The number belongs to another party.
        NumberInUse = NUMBER_IN_USE;
        /// A change of number is open already.
        ChangeAlreadyOpen { effective_at: Option<Instant> } = CHANGE_ALREADY_OPEN;
        /// The identity number is held by another party, whose ID is not told.
        IdentityAlreadyRegistered = IDENTITY_ALREADY_REGISTERED;
        /// An open duplicate case blocks the level.
        DuplicateUnderReview = DUPLICATE_UNDER_REVIEW;
        /// The same person proposes and approves.
        SecondPersonRequired = SECOND_PERSON_REQUIRED;
        /// The field or the purpose is not registered for the caller.
        FieldNotPermitted = FIELD_NOT_PERMITTED;
        /// The daily limit of full views is reached.
        RevealLimitReached = REVEAL_LIMIT_REACHED;
        /// A customer changes a verified field.
        VerifiedFieldLocked = VERIFIED_FIELD_LOCKED;
        /// The relation would be to itself, double or a cycle.
        RelationNotValid = RELATION_NOT_VALID;
        /// There is no consent to match contacts.
        ContactMatchingNotAllowed = CONTACT_MATCHING_NOT_ALLOWED;
        /// The limit of numbers for a call or a day is reached.
        ContactMatchingLimit = CONTACT_MATCHING_LIMIT;
        /// No active relation gives the right.
        NoRightToAct = NO_RIGHT_TO_ACT;
        /// The number or the evidence is not proven.
        ProofMissing = PROOF_MISSING;
        /// The outside account or text is deleted, erased or unknown.
        PrivateValueNotFound = PRIVATE_VALUE_NOT_FOUND;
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
