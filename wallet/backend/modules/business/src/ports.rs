// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others: `onboarding`, `wallets`, `parties` and `identity`. It
//! reaches them only through this trait. No answer is never a yes.

use kit_contract::Refused;
use kit_db::{Tx, Work};
use kit_ids::{ApprovalId, PartyId, RelationId, WalletId};

/// Nobody could be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unavailable;

/// Why `parties` did not give a right.
#[derive(Debug)]
pub enum Denied {
    /// Its refusal, which is passed on as it is (`BUS-002`).
    Refused(Box<Refused>),
    /// No answer.
    Unavailable,
}

/// What `onboarding` says of an approved business application.
#[derive(Clone, Debug)]
pub struct Application {
    /// The organisation.
    pub organisation: PartyId,
    /// The owners named in the application.
    pub owners: Vec<PartyId>,
    /// Region of the organisation.
    pub region: Option<String>,
}

/// The other modules. Every change here gives the same result when it is asked again.
pub trait Others: crate::Engine {
    /// The approved application with this ID.
    fn application<'a>(&'a self, application: &'a str) -> Work<'a, Application, Unavailable>;
    /// Opens the first wallet of the company with `wallet.Open`, once for each application.
    fn open_wallet<'a>(
        &'a self,
        organisation: PartyId,
        application: &'a str,
    ) -> Work<'a, WalletId, Unavailable>;
    /// The relation `business_user_of` with these codes, added and accepted; the one that
    /// stands already if there is one.
    fn add_relation<'a>(
        &'a self,
        person: PartyId,
        organisation: PartyId,
        codes: &'a [&'static str],
    ) -> Work<'a, RelationId, Unavailable>;
    /// Gives a relation these codes.
    fn sync_relation<'a>(
        &'a self,
        relation: RelationId,
        codes: &'a [&'static str],
    ) -> Work<'a, (), Unavailable>;
    /// Ends a relation.
    fn end_relation(&self, relation: RelationId) -> Work<'_, (), Unavailable>;
    /// Ends the sessions in which the person acts for the organisation (`BUS-008`).
    fn end_sessions(&self, person: PartyId, organisation: PartyId) -> Work<'_, (), Unavailable>;
    /// Whether `identity` has verified the PIN of this approval, for this content alone, in a
    /// USSD session of this person that still lives (`IDN-111`). Its refusal, as of a wrong
    /// PIN, is passed on. Until it is joined nobody answers.
    fn ussd_proof<'a>(
        &'a self,
        _person: PartyId,
        _approval: ApprovalId,
        _content: &'a str,
    ) -> Work<'a, (), Denied> {
        silent(Denied::Unavailable)
    }
    /// Whether this P-256 key signed the text (`BUS-100`). Until joined nobody answers.
    fn verifies<'a>(
        &'a self,
        _public_key: &'a str,
        _text: &'a str,
        _signature: &'a [u8],
    ) -> Work<'a, bool, Unavailable> {
        silent(Unavailable)
    }
    /// `party.CheckRight`, outside a transaction.
    fn check_right(
        &self,
        person: PartyId,
        organisation: PartyId,
        code: &'static str,
    ) -> Work<'_, (), Denied>;
    /// `party.CheckRight` in the database that both share, inside the transaction that writes.
    fn check_right_in<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        person: PartyId,
        organisation: PartyId,
        code: &'static str,
    ) -> Work<'t, (), Denied>;
}

/// The others before they are joined: every question stays without an answer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unjoined;

impl crate::Engine for Unjoined {}

fn silent<'a, T: Send + 'a, E: Send + 'a>(error: E) -> Work<'a, T, E> {
    Box::pin(core::future::ready(Err(error)))
}

impl Others for Unjoined {
    fn application<'a>(&'a self, _: &'a str) -> Work<'a, Application, Unavailable> {
        silent(Unavailable)
    }
    fn open_wallet<'a>(&'a self, _: PartyId, _: &'a str) -> Work<'a, WalletId, Unavailable> {
        silent(Unavailable)
    }
    fn add_relation<'a>(
        &'a self,
        _: PartyId,
        _: PartyId,
        _: &'a [&'static str],
    ) -> Work<'a, RelationId, Unavailable> {
        silent(Unavailable)
    }
    fn sync_relation<'a>(
        &'a self,
        _: RelationId,
        _: &'a [&'static str],
    ) -> Work<'a, (), Unavailable> {
        silent(Unavailable)
    }
    fn end_relation(&self, _: RelationId) -> Work<'_, (), Unavailable> {
        silent(Unavailable)
    }
    fn end_sessions(&self, _: PartyId, _: PartyId) -> Work<'_, (), Unavailable> {
        silent(Unavailable)
    }
    fn check_right(&self, _: PartyId, _: PartyId, _: &'static str) -> Work<'_, (), Denied> {
        silent(Denied::Unavailable)
    }
    fn check_right_in<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
        _: &'static str,
    ) -> Work<'t, (), Denied> {
        silent(Denied::Unavailable)
    }
}
