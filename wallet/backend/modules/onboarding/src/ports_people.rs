// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What linking and assisted capture need from the bank and from `agents`. As everywhere, a
//! missing answer is never a yes.

use core::future::Future;

use kit_ids::{OutletId, PartyId};

use crate::{Identity, OnboardingLinkFactor};

/// A customer of the bank, as `core_banking.FindCustomer` knows him.
#[derive(Clone, PartialEq, Eq)]
pub struct BankCustomer {
    /// Customer number at the bank.
    pub reference: String,
    /// Phone that the bank knows.
    pub phone: String,
    /// Identity number, name and date of birth.
    pub identity: Identity,
    /// Which data the bank holds proven, as the country pack names it.
    pub data_class: String,
}

impl core::fmt::Debug for BankCustomer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("BankCustomer")
    }
}

/// The connector `core_banking` and the owners of the strong factors.
pub trait BankLink {
    /// Every customer that matches the number and, if given, the reference.
    fn find_customers(
        &self,
        phone: &str,
        reference: Option<&str>,
    ) -> impl Future<Output = Option<Vec<BankCustomer>>> + Send;
    /// Whether the proof is one of this factor for this very customer of the bank. Without a
    /// customer the same work is done and the answer is no.
    fn factor(
        &self,
        factor: OnboardingLinkFactor,
        proof: Option<&str>,
        customer: Option<&str>,
    ) -> impl Future<Output = Option<bool>> + Send;
    /// Records the customer number of the bank for the party; safe to ask again.
    fn record_bank_reference(
        &self,
        party: PartyId,
        reference: &str,
    ) -> impl Future<Output = Option<()>> + Send;
}

/// The module `agents`.
pub trait Agents {
    /// Whether this person acts for this outlet.
    fn works_at(
        &self,
        agent: PartyId,
        outlet: OutletId,
    ) -> impl Future<Output = Option<bool>> + Send;
    /// Whether the number is one of the person who captures, or of the outlet.
    fn own_number(
        &self,
        capturer: &str,
        outlet: Option<OutletId>,
        phone: &str,
    ) -> impl Future<Output = Option<bool>> + Send;
}
