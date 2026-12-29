// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What orders and suppliers need from `movement`, `guard` and `parties`. A method that is not
//! joined answers that nobody could be asked, which is never a yes.

use kit_contract::{EntityRef, KeptApproval, Masked};
use kit_db::Work;
use kit_ids::{Instant, PartyId, QuoteId, WalletId};
use kit_money::Money;

use crate::{BusinessNameCheck, BusinessRequirement, BusinessSignIn, Unavailable};

/// A price of `movement` for a payment with a second person.
#[derive(Clone, Debug)]
pub struct Quoted {
    /// The quote.
    pub quote: QuoteId,
    /// The type of the movement.
    pub movement_type: String,
    /// The fee, where there is one.
    pub fee: Option<Money>,
}

/// What the owner of a content says of one that waits for approval.
#[derive(Clone, Debug)]
pub struct Facts {
    /// The organisation that pays.
    pub organisation: PartyId,
    /// The person who prepared it.
    pub creator: PartyId,
    /// The account that pays.
    pub wallet: WalletId,
    /// The amount, for a mandate its largest.
    pub amount: Money,
    /// The type of the movement.
    pub movement_type: String,
    /// Hash of the content that every approver confirms, as 64 hexadecimal characters.
    pub content_hash: String,
    /// Where the money goes: an outside account or a wallet.
    pub target: String,
    /// The end of the time of the owner of the content.
    pub deadline: Option<Instant>,
}

/// What `parties` knows of a bank account outside.
#[derive(Clone, Debug)]
pub struct OutsideAccount {
    /// The number as it may be shown.
    pub masked: Masked,
    /// Keyed hash of the bank details, which finds the same account again.
    pub hash: [u8; 32],
    /// The answer of the name check.
    pub name_check: BusinessNameCheck,
}

/// Whether the other part took what was handed to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// It acts on it.
    Accepted,
    /// It refuses it as a whole.
    Refused,
}

fn silent<'a, T: Send + 'a>() -> Work<'a, T, Unavailable> {
    Box::pin(core::future::ready(Err(Unavailable)))
}

/// Every call gives the same result when it is made again.
pub trait Engine: Send + Sync {
    /// Submits the payment of company software as a movement that awaits approval, once for
    /// each key; answers its ID.
    fn submit<'a>(
        &'a self,
        _organisation: PartyId,
        _software: PartyId,
        _wallet: WalletId,
        _target: &'a str,
        _amount: Money,
        _key: &'a str,
    ) -> Work<'a, String, Unavailable> {
        silent()
    }
    /// `movement.Quote` with the second person that the rules ask for.
    fn quote<'a>(
        &'a self,
        _organisation: PartyId,
        _person: PartyId,
        _wallet: WalletId,
        _target: &'a str,
        _amount: Money,
        _required: &'a BusinessRequirement,
    ) -> Work<'a, Quoted, Unavailable> {
        silent()
    }
    /// The facts of a movement or mandate that waits for approval.
    fn facts<'a>(&'a self, _content: &'a str) -> Work<'a, Facts, Unavailable> {
        silent()
    }
    /// `movement.DecideApproval` with the evidence of all approvers, unchanged.
    fn release<'a>(
        &'a self,
        _organisation: PartyId,
        _content: &'a str,
        _approvals: &'a [KeptApproval],
    ) -> Work<'a, Taken, Unavailable> {
        silent()
    }
    /// Cancels what waited for an order that will never be approved.
    fn cancel<'a>(
        &'a self,
        _organisation: PartyId,
        _content: &'a str,
    ) -> Work<'a, (), Unavailable> {
        silent()
    }
    /// `guard.RegisterCompanyRule`, with the evidence of the administrators.
    fn register_rule<'a>(
        &'a self,
        _account: &'a str,
        _change: &'a str,
        _content_hash: &'a str,
        _approvals: &'a [KeptApproval],
    ) -> Work<'a, Taken, Unavailable> {
        silent()
    }
    /// The bank account with this reference, or nothing where the company has none such.
    fn outside_account<'a>(
        &'a self,
        _organisation: PartyId,
        _external: &'a str,
    ) -> Work<'a, Option<OutsideAccount>, Unavailable> {
        silent()
    }
    /// The sign-ins of a person for this company as `identity` knows them, newest first, at
    /// most 100: time, place and kind of device, never a web address or an ID of a device.
    fn sign_ins(
        &self,
        _organisation: PartyId,
        _person: PartyId,
    ) -> Work<'_, Vec<BusinessSignIn>, Unavailable> {
        silent()
    }
    /// What the other parts hold open for the organisation, such as money in its wallets.
    fn obligations<'a>(
        &'a self,
        _organisation: PartyId,
        _wallets: &'a [String],
    ) -> Work<'a, Vec<EntityRef>, Unavailable> {
        silent()
    }
}
