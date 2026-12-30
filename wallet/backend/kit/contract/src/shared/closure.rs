// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module owes a customer who leaves (onboarding.md §4, `ONB-071`, `ONB-074`).

use kit_ids::{CaseId, PartyId};

use super::operation;
use crate::{Access, Approval, Code, Effect, EntityRef, Module, NoError, Operation};

const ACCESS: &[Access] = &[Access::modules(&[Module::Onboarding], &[Approval::None])];
const LIST: Operation = operation(
    "ListObligations",
    "ClosureParticipant.ListObligations",
    ACCESS,
);
const CLOSE: Operation = Operation {
    effect: Effect::Acts,
    steps: &["close"],
    ..operation("Close", "ClosureParticipant.Close", ACCESS)
};

crate::codes! {
    /// What kind of obligation keeps a customer.
    pub enum ObligationKind {
        /// Money that is left or missing.
        Balance = "OBLIGATION_KIND_BALANCE", "balance";
        /// A loan that is not repaid.
        Loan = "OBLIGATION_KIND_LOAN", "loan";
        /// A card that is not ended.
        Card = "OBLIGATION_KIND_CARD", "card";
        /// A membership in a group.
        Group = "OBLIGATION_KIND_GROUP", "group";
        /// A payment that is not final.
        PendingPayment = "OBLIGATION_KIND_PENDING_PAYMENT", "pending_payment";
        /// Anything else.
        Other = "OBLIGATION_KIND_OTHER", "other";
    }
}

crate::message! {
    /// One thing that must be settled before the customer can leave.
    pub struct Obligation {
        /// What kind it is.
        kind: ObligationKind,
        /// The thing itself; absent if it has no ID.
        reference: Option<EntityRef>,
        /// The action that settles it.
        action: Code,
    }

    /// Request of `ListObligations`.
    pub struct ListObligationsRequest {
        /// The customer.
        party_id: PartyId,
    }

    /// Answer of `ListObligations`.
    pub struct ListObligationsResponse {
        /// Every obligation; empty if there is none.
        obligations: Vec<Obligation>,
    }

    /// Request of `Close`.
    pub struct CloseRequest {
        /// The customer.
        party_id: PartyId,
        /// The closure for which it is done.
        closure_id: CaseId,
    }

    /// Answer of `Close`.
    pub struct CloseResponse {}
}

crate::interface! {
    /// A module that holds obligations of customers and ends what it keeps for them.
    pub trait ClosureParticipant, ClosureDoor, NoError {
        /// Every obligation of a customer.
        reads ListObligations(LIST) fn list_obligations(ListObligationsRequest) -> ListObligationsResponse;
        /// Ends everything that the module keeps for a customer, as its document says. Can be
        /// asked for again after a crash.
        acts Close(CLOSE) fn close(CloseRequest) -> CloseResponse;
    }
}

/// Samples for the fake: a customer with one obligation, and one without.
pub const CASES: &str = include_str!("closure.json");

#[cfg(feature = "fake")]
crate::fake! {
    /// Answers for a module that takes part in a closure.
    pub struct ClosureFake for crate::shared::closure: ClosureParticipant(NoError);
        reads ListObligations fn list_obligations(ListObligationsRequest) -> ListObligationsResponse;
        acts Close fn close(CloseRequest) -> CloseResponse;
}

/// The checks that every implementation passes with the samples of its own module, fake or real.
///
/// The samples show each kind of obligation that the document of the module names; a kind that
/// no sample shows is not checked. A module without obligations shows the empty list.
#[cfg(feature = "suite")]
pub async fn suite(bench: &impl crate::suite::Bench, cases: &str) -> Vec<String> {
    crate::suite::run::<_, NoError>(bench, OPERATIONS, cases, &[]).await
}
