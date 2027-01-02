// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payments::Parties` over the real `parties` and `wallets`. What those modules do not
//! offer stays refused.

use std::future::{Future, ready};
use std::sync::Arc;

use kit_contract::{Admitted, Call, Code, Declared, Module, PersonalText, Principal, Refusal};
use kit_db::{Cause, Context, DbError};
use kit_ids::{CellId, Instant, PartyId, PrivateTextId, WalletId};
use kit_money::Currency;
use parties::{
    GetMaskedRequest, GetNoteRequest, PartyApi, PartyError, PartyNote, PartyNoteKind, PartyState,
    PartyTextLine, PutNoteRequest,
};
use payments::{Answered, Down, Parties, PaymentSource};
use wallets::{GetRequest, NativeWallets, WalletApi, WalletKind};

/// What the adapter is made of.
#[derive(Clone)]
pub struct People {
    /// `parties`.
    pub parties: parties::Parties,
    /// A context of one call over the database of `parties`.
    pub context: Arc<dyn Fn() -> Option<Context> + Send + Sync>,
    /// `wallets`.
    pub wallets: NativeWallets,
    /// A context of one call over the database from which `wallets` is read.
    pub money: Arc<dyn Fn() -> Option<Context> + Send + Sync>,
    /// The cell of the program.
    pub cell: CellId,
    /// The end of the time for a call.
    pub deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
}

/// Why `payments` reads the text of a note.
struct Shown;

impl kit_class::Purpose for Shown {
    fn name(&self) -> &'static str {
        "payment_screen"
    }
}

struct Stored;

impl From<DbError> for Stored {
    fn from(_: DbError) -> Self {
        Self
    }
}

impl People {
    /// A call of the module `payments` itself.
    fn own<O: Declared>(&self, key: Option<[u8; 16]>) -> Answered<Admitted<O>> {
        let purpose = Module::Payments.purposes().first().ok_or(Down)?;
        let principal = Principal::module(self.cell, Module::Payments, purpose).ok_or(Down)?;
        let mut call = Call::new(principal, (self.deadline)());
        if let Some(key) = key {
            call = call.with_key(crate::movements::key_text(key).ok_or(Down)?);
        }
        Admitted::check(&call).map_err(|_| Down)
    }

    fn context(&self) -> Answered<Context> {
        (self.context)().ok_or(Down)
    }

    async fn note(&self, reference: &str) -> Answered<Option<String>> {
        let id = PrivateTextId::parse(reference).map_err(|_| Down)?;
        let request = GetNoteRequest {
            note_id: id,
            purpose: Code::parse("own_records").map_err(|_| Down)?,
        };
        let admitted = self.own::<parties::op::GetNote>(None)?;
        let mut ctx = self.context()?;
        let found = match self.parties.get_note(&mut ctx, &admitted, request).await {
            Ok(found) => found,
            Err(Refusal::Module(PartyError::PrivateValueNotFound)) => return Ok(None),
            Err(_) => return Err(Down),
        };
        // A note of another kind is not one that `payments` stored.
        if found.kind != PartyNoteKind::Label {
            return Err(Down);
        }
        let mut lines = found.lines.into_iter().filter_map(|line| line.text);
        Ok(lines.next().map(|text| text.reveal_for(&Shown).to_owned()))
    }
}

impl Parties for People {
    async fn source_currency(
        &self,
        party: &str,
        source: &PaymentSource,
    ) -> Answered<Option<Currency>> {
        // Whose a linked account is, no module says here.
        let PaymentSource::WalletId(id) = source else {
            return Err(Down);
        };
        let id = WalletId::parse(&id.to_string()).map_err(|_| Down)?;
        let admitted = self.own::<wallets::op::Get>(None)?;
        let mut ctx = (self.money)().ok_or(Down)?;
        let request = GetRequest { wallet_id: id };
        let found = self.wallets.get(&mut ctx, &admitted, request).await;
        let found = found.map_err(|_| Down)?.wallet;
        // Another wallet than the one that was asked for is no answer.
        if found.id != id {
            return Err(Down);
        }
        let own = found.kind == WalletKind::Customer
            && found
                .party_id
                .is_some_and(|owner| owner.to_string() == party);
        Ok(own.then_some(found.currency))
    }

    async fn active(&self, party: &str) -> Answered<bool> {
        let id = PartyId::parse(party).map_err(|_| Down)?;
        let admitted = self.own::<parties::op::GetMasked>(None)?;
        let mut ctx = self.context()?;
        let request = GetMaskedRequest { party_id: id };
        match self.parties.get_masked(&mut ctx, &admitted, request).await {
            Ok(found) if found.party.party_id != id => Err(Down),
            Ok(found) => Ok(found.party.state == PartyState::Active),
            Err(Refusal::Module(PartyError::PartyNotFound)) => Ok(false),
            Err(_) => Err(Down),
        }
    }

    fn own_number(&self, _: &str, _: &str) -> impl Future<Output = Answered<bool>> + Send {
        // Whose number it is, the running part asks `identity`; here nobody knows.
        ready(Err(Down))
    }

    fn put_reference(
        &self,
        _: &str,
        _: &str,
        _: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send {
        // `parties` has no kind of outside account for a number or a customer reference.
        ready(Err(Down))
    }

    fn reference(&self, _: &str) -> impl Future<Output = Answered<Option<String>>> + Send {
        ready(Err(Down))
    }

    async fn put_note(&self, party: &str, text: &str, key: [u8; 16]) -> Answered<String> {
        // `parties` does not yet keep the key, so a repeat stores the text again.
        let request = PutNoteRequest {
            owner_id: PartyId::parse(party).map_err(|_| Down)?,
            notes: vec![PartyNote {
                kind: PartyNoteKind::Label,
                lines: vec![PartyTextLine {
                    text: Some(PersonalText::new(text.to_owned())),
                }],
                expires_at: None,
            }],
            purpose: Code::parse("own_records").map_err(|_| Down)?,
        };
        let admitted = self.own::<parties::op::PutNote>(Some(key))?;
        let mut ctx = self.context()?;
        let stored = ctx
            .transaction_boxed(Cause::operation("payment.PutNote"), |tx| {
                let (request, admitted) = (request.clone(), &admitted);
                Box::pin(async move {
                    let stored = self.parties.put_note(tx, admitted, request).await;
                    stored.map_err(|_| Stored)
                })
            })
            .await;
        let mut ids = stored.map_err(|_: Stored| Down)?.note_ids.into_iter();
        let (Some(one), None) = (ids.next(), ids.next()) else {
            return Err(Down);
        };
        Ok(one.to_string())
    }

    async fn notes(&self, references: &[&str]) -> Answered<Vec<Option<String>>> {
        // `parties` reads one note a call.
        let mut texts = Vec::with_capacity(references.len());
        for reference in references {
            texts.push(self.note(reference).await?);
        }
        Ok(texts)
    }
}
