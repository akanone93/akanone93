// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What direct debits of a company need from the pack, the features, messages and the
//! connector `payment_network`. A method that is not joined answers that nobody could be
//! asked, which is never a yes: the debits are off.

use kit_db::Work;
use kit_ids::{CalendarDate, MovementId, PartyId, WalletId};
use kit_money::Money;

use crate::{Container, Unavailable};

/// What the pack says of debits, given only while `debits.allowed` of the pack AND the
/// feature `direct_debit` are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebitTerms {
    /// `debits.noticeDays`.
    pub notice_days: u16,
    /// `debits.refundDays`.
    pub refund_days: u16,
    /// The longest life of a mandate from its signing day.
    pub mandate_days: u16,
}

/// One debit of one payer. It has no `Debug`: it names a payer.
pub struct Charge {
    /// The same for every attempt, and what the outcome is read by.
    pub reference: String,
    /// The account of the company that receives.
    pub wallet: WalletId,
    /// The payer account in the vault.
    pub payer: String,
    /// Amount.
    pub amount: Money,
    /// Reference of the mandate.
    pub mandate: String,
    /// Days from today until the debit.
    pub days_left: u16,
}

/// What the network answered when a debit was handed over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Collected {
    /// It has the debit.
    Accepted,
    /// It does not take it, with its code.
    Refused(String),
}

/// What the network says of a debit that was handed over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebitOutcome {
    /// Nobody can say yet.
    Unknown,
    /// On its way.
    Pending,
    /// The money came, with this movement.
    Settled(MovementId),
    /// The debit was not carried out, with the code of the network.
    Rejected(String),
    /// It settled with this movement and then came back.
    Returned {
        /// The movement of the settlement.
        movement: MovementId,
        /// What the network took back, in minor units.
        units: i64,
        /// Its code.
        code: String,
    },
}

/// An uploaded mandate as the network and the payer hear of it.
#[derive(Clone, Debug)]
pub struct AskedMandate {
    /// The same for every attempt.
    pub id: String,
    /// The payer account in the vault.
    pub payer: String,
    /// Reference of the mandate.
    pub reference: String,
    /// The largest amount of one debit.
    pub largest: Money,
    /// When the payer signed it.
    pub signed_on: CalendarDate,
}

/// What the payer or the bank of the payer said of a mandate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayerSays {
    /// This network has no way to ask.
    NotAsked,
    /// They were asked and have not answered.
    Waiting,
    /// They allow it.
    Yes,
    /// They do not.
    No,
}

fn silent<'a, T: Send + 'a>() -> Work<'a, T, Unavailable> {
    Box::pin(core::future::ready(Err(Unavailable)))
}

/// Every call gives the same result when it is made again with the same reference.
pub trait Debits: Send + Sync {
    /// The terms, or nothing where debits are off.
    fn terms(&self, _organisation: PartyId) -> Work<'_, Option<DebitTerms>, Unavailable> {
        silent()
    }
    /// All fees of the debits of this file.
    fn fee<'a>(
        &'a self,
        _organisation: PartyId,
        _debits: &'a Container,
    ) -> Work<'a, Money, Unavailable> {
        silent()
    }
    /// The customer whose account this is, or nothing where the wallet does not know.
    fn payer_of<'a>(
        &'a self,
        _organisation: PartyId,
        _account: &'a str,
    ) -> Work<'a, Option<PartyId>, Unavailable> {
        silent()
    }
    /// Asks the payer or the bank of the payer, once for each ID, and says what is known.
    fn ask_payer<'a>(
        &'a self,
        _organisation: PartyId,
        _mandate: &'a AskedMandate,
    ) -> Work<'a, PayerSays, Unavailable> {
        silent()
    }
    /// Tells this customer of a mandate that now holds and how to end it, once for each ID.
    fn tell_payer<'a>(
        &'a self,
        _organisation: PartyId,
        _payer: PartyId,
        _mandate: &'a AskedMandate,
    ) -> Work<'a, (), Unavailable> {
        silent()
    }
    /// Tells the payer of the debit that comes.
    fn announce<'a>(
        &'a self,
        _organisation: PartyId,
        _charge: &'a Charge,
    ) -> Work<'a, (), Unavailable> {
        silent()
    }
    /// `payment_network.CollectDebit`.
    fn collect_debit<'a>(
        &'a self,
        _organisation: PartyId,
        _charge: &'a Charge,
    ) -> Work<'a, Collected, Unavailable> {
        silent()
    }
    /// The hold of the reserve of the debit of this reference.
    fn hold<'a>(
        &'a self,
        _organisation: PartyId,
        _wallet: WalletId,
        _reference: &'a str,
        _amount: Money,
    ) -> Work<'a, (), Unavailable> {
        silent()
    }
    /// Ends the hold of this reference and frees what is left of it; a hold that never stood
    /// is ended too.
    fn release<'a>(
        &'a self,
        _organisation: PartyId,
        _reference: &'a str,
    ) -> Work<'a, (), Unavailable> {
        silent()
    }
    /// Books a return: first `reserve` out of the hold, then the rest against the account.
    /// Answers how much of `amount` the two covered together.
    fn book_return<'a>(
        &'a self,
        _organisation: PartyId,
        _wallet: WalletId,
        _reference: &'a str,
        _amount: Money,
        _reserve: Money,
    ) -> Work<'a, Money, Unavailable> {
        silent()
    }
    /// Reads the debit of this reference again.
    fn debit_outcome<'a>(
        &'a self,
        _organisation: PartyId,
        _reference: &'a str,
    ) -> Work<'a, DebitOutcome, Unavailable> {
        silent()
    }
}

/// Debits before they are joined: off.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnjoinedDebits;

impl Debits for UnjoinedDebits {}
