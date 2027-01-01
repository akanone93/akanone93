// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `Directory`: the facts of a wallet from `wallet.Get` and of its owner from
//! `party.GetMasked`, read at every call. Nothing is kept in this program, so a program that
//! was started again goes on with the movements that it finds. Only an active party pays or is
//! paid. Every answer is compared with what was asked.

use std::collections::BTreeMap;
use std::sync::Arc;

use kit_contract::{Admitted, Call, Code, Declared, Module, PersonalText, Principal, Refusal};
use kit_db::{Database, DbError, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{CellId, Instant, PartyId, WalletId};
use movement::{Directory, WalletFacts};
use parties::{
    FindByValueRequest, GetMaskedRequest, Parties, PartyApi, PartyError, PartyMasked, PartyState,
    PartyValueKind,
};
use pricing_limits as pricing;
use wallets::{
    GetRequest, ListRequest, NativeWallets, Wallet, WalletApi, WalletHolder, WalletHolderRight,
    WalletHolderState, WalletKind, WalletSigning,
};

use crate::context;

/// The reason for which the masked name of a payee is read: to show it to the payer.
struct Payee;

impl kit_class::Purpose for Payee {
    fn name(&self) -> &'static str {
        "movement.payee"
    }
}

/// What [`Receivers`] is made of.
pub struct ReceiversParts {
    /// The parties.
    pub parties: Parties,
    /// The sign-in of the part that serves them.
    pub people: Database,
    /// The wallets.
    pub wallets: NativeWallets,
    /// The sign-in of the engine, with connections of its own: the engine asks from inside its
    /// transaction, and a shared pool would run dry with each connection waiting for another.
    pub engine: Database,
    /// The cell.
    pub cell: CellId,
    /// The place of the customers in the rules of limits.
    pub home: pricing::Code,
    /// Until when a call may run; the deadline that each request carries.
    pub deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
}

/// The receivers of payments and the facts of wallets.
pub struct Receivers {
    parts: ReceiversParts,
}

impl Receivers {
    /// Over these parts.
    #[must_use]
    pub const fn new(parts: ReceiversParts) -> Self {
        Self { parts }
    }

    fn call<O: Declared>(&self) -> Option<Admitted<O>> {
        let purpose = Module::Movement.purposes().first()?;
        let principal = Principal::module(self.parts.cell, Module::Movement, purpose)?;
        let deadline = (self.parts.deadline)();
        Admitted::check(&Call::new(principal, deadline)).ok()
    }

    /// The one active person behind a number. Nothing for an unknown number, more than one
    /// party or a failure.
    pub async fn find(&self, number: &str) -> Option<PartyId> {
        let request = FindByValueRequest {
            kind: PartyValueKind::Phone,
            value: PersonalText::new(number.to_owned()),
            register: None,
            document_type: None,
            issuing_country: None,
            reason_code: Code::parse("payment").ok()?,
        };
        let admitted = self.call::<parties::op::FindByValue>()?;
        let mut ctx = context(&self.parts.people, "movement")?;
        let found = self
            .parts
            .parties
            .find_by_value(&mut ctx, &admitted, request);
        let mut matches = found.await.ok()?.matches.into_iter();
        let (one, None) = (matches.next()?, matches.next()) else {
            return None;
        };
        (one.state == PartyState::Active).then_some(one.party_id)
    }

    /// The first wallet of a person, as `wallet.List` shows it to the engine.
    pub async fn wallet_of(&self, party: PartyId) -> Option<WalletId> {
        let request = ListRequest {
            number: None,
            party_id: Some(party),
            owner_ref: None,
            kind: Some(WalletKind::Customer),
            currency: None,
            state: None,
            page_size: Some(1),
            page_token: None,
        };
        let admitted = self.call::<wallets::op::List>()?;
        let mut ctx = context(&self.parts.engine, "movement")?;
        let listed = self.parts.wallets.list(&mut ctx, &admitted, request);
        let first = listed.await.ok()?.wallets.into_iter().next()?;
        (first.party_id == Some(party)).then_some(first.id)
    }

    /// The party if it may pay or be paid; nothing for any other state.
    async fn party(&self, id: PartyId) -> Result<Option<PartyMasked>, DbError> {
        let admitted = self
            .call::<parties::op::GetMasked>()
            .ok_or(DbError::Unavailable)?;
        let mut ctx = context(&self.parts.people, "movement").ok_or(DbError::Unavailable)?;
        let request = GetMaskedRequest { party_id: id };
        let answer = self
            .parts
            .parties
            .get_masked(&mut ctx, &admitted, request)
            .await;
        match answer {
            // A merged party answers with its survivor, which is another one than asked.
            Ok(found) => Ok(Some(found.party)
                .filter(|party| party.party_id == id && party.state == PartyState::Active)),
            Err(Refusal::Module(PartyError::PartyNotFound)) => Ok(None),
            Err(_) => Err(DbError::Unavailable),
        }
    }

    async fn facts(
        &self,
        wallet: Wallet,
        holders: Vec<WalletHolder>,
    ) -> Result<Option<WalletFacts>, DbError> {
        let Some(owner) = wallet
            .party_id
            .filter(|_| wallet.kind == WalletKind::Customer)
        else {
            return Ok(None);
        };
        let Some(party) = self.party(owner).await? else {
            return Ok(None);
        };
        let code = |text: &str| pricing::Code::parse(text).map_err(|_| DbError::Unavailable);
        let keys = BTreeMap::from([
            (pricing::Scope::Party, code(&owner.to_string())?),
            (pricing::Scope::Wallet, code(&wallet.id.to_string())?),
        ]);
        let places = pricing::Places {
            customer: Some(self.parts.home.clone()),
            outlet: None,
            seller: None,
        };
        let facts =
            pricing::Facts::default().with(pricing::CodeField::Level, code(party.level.code())?);
        // Without a name the engine books nothing and the movement waits.
        let name = party
            .display_name
            .map(|name| name.reveal_for(&Payee).clone());
        let holders = holders.into_iter().filter(|holder| {
            holder.state == WalletHolderState::Active && holder.right != WalletHolderRight::Guardian
        });
        Ok(Some(WalletFacts {
            holders: holders.map(|holder| holder.party_id).collect(),
            all_sign: wallet.signing == WalletSigning::All,
            owner,
            number: wallet.number.as_str().to_owned(),
            name: name.unwrap_or_default(),
            // No assurance and no age of a phone can be read here yet: none is claimed.
            limits: pricing::LimitSide {
                facts,
                places,
                keys,
            },
        }))
    }

    async fn read(&self, wallet: WalletId) -> Result<Option<WalletFacts>, DbError> {
        let admitted = self
            .call::<wallets::op::Get>()
            .ok_or(DbError::Unavailable)?;
        let mut ctx = context(&self.parts.engine, "movement").ok_or(DbError::Unavailable)?;
        let request = GetRequest { wallet_id: wallet };
        match self.parts.wallets.get(&mut ctx, &admitted, request).await {
            Ok(found) if found.wallet.id == wallet => self.facts(found.wallet, found.holders).await,
            Err(Refusal::Passed(refused)) if is_unknown(&refused) => Ok(None),
            // Another wallet than asked, or not known, which is not the same as not there.
            _ => Err(DbError::Unavailable),
        }
    }
}

fn is_unknown(refused: &kit_contract::Refused) -> bool {
    let unknown = kit_contract::Refused::from(GeneralError::NotFound);
    refused.failure.code() == unknown.failure.code()
}

impl Directory for Receivers {
    fn wallet<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError> {
        Box::pin(self.read(wallet))
    }
}
