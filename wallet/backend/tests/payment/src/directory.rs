// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `Directory`: the facts of a wallet from `wallet.Get`, the name of its owner as
//! `party.FindByValue` has shown it to the payer, and their level as `party` has told it in
//! its events. `party` reads neither by the ID of a party yet. Without a name the engine books
//! nothing and the movement waits; without a level no price applies and it is refused.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use kit_contract::{Admitted, Call, Code, Declared, Module, PersonalText, Principal, Refusal};
use kit_db::{Database, DbError, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{CellId, Instant, PartyId, WalletId};
use movement::{Directory, WalletFacts};
use parties::{
    FindByValueRequest, Outbox, Parties, PartyApi, PartyEvent, PartyState, PartyValueKind,
};
use pricing_limits as pricing;
use wallets::{GetRequest, ListRequest, NativeWallets, Wallet, WalletApi, WalletKind};

use crate::context;

/// The reason for which the masked name of a payee is read: to show it to the payer.
struct Payee;

impl kit_class::Purpose for Payee {
    fn name(&self) -> &'static str {
        "movement.payee"
    }
}

/// The levels of persons, as the events of `party` tell them. The later program keeps them in
/// its database; here they live as long as this value.
#[derive(Default)]
pub struct Levels(Mutex<BTreeMap<PartyId, pricing::Code>>);

impl Levels {
    fn of(&self, party: PartyId) -> Option<pricing::Code> {
        let levels = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        levels.get(&party).cloned()
    }
}

impl Outbox for Levels {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: String,
        event: PartyEvent,
    ) -> Work<'t, (), DbError> {
        let mut levels = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // A change that is taken back afterwards is told again with what then stands.
        match event {
            PartyEvent::LevelChanged(change) => {
                match pricing::Code::parse(change.new_level.code()) {
                    Ok(level) => levels.insert(change.party_id, level),
                    Err(_) => levels.remove(&change.party_id),
                };
            }
            PartyEvent::Erased(erased) => {
                levels.remove(&erased.party_id);
            }
            _ => {}
        }
        Box::pin(async { Ok(()) })
    }
}

/// What [`Receivers`] is made of.
pub struct ReceiversParts {
    /// The parties.
    pub parties: Parties,
    /// The levels that the events of the parties have told.
    pub levels: Arc<Levels>,
    /// The sign-in of the part that serves them.
    pub people: Database,
    /// The wallets.
    pub wallets: NativeWallets,
    /// The sign-in of the part that serves the engine.
    pub engine: Database,
    /// The cell.
    pub cell: CellId,
    /// The place of the customers in the rules of limits.
    pub home: pricing::Code,
    /// Until when a call may run; the deadline that each request carries.
    pub deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
}

/// The receivers that this program has looked up, and the facts of wallets.
pub struct Receivers {
    parts: ReceiversParts,
    names: Mutex<BTreeMap<PartyId, String>>,
}

impl Receivers {
    /// Nobody is known yet.
    #[must_use]
    pub fn new(parts: ReceiversParts) -> Self {
        Self {
            parts,
            names: Mutex::default(),
        }
    }

    fn call<O: Declared>(&self) -> Option<Admitted<O>> {
        let purpose = Module::Movement.purposes().first()?;
        let principal = Principal::module(self.parts.cell, Module::Movement, purpose)?;
        let deadline = (self.parts.deadline)();
        Admitted::check(&Call::new(principal, deadline)).ok()
    }

    /// The one active person behind a number, whose masked name is then known. Nothing for an
    /// unknown number, more than one party or a failure.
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
        if one.state != PartyState::Active {
            return None;
        }
        let name = one.display_name?.reveal_for(&Payee).clone();
        let mut names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        names.insert(one.party_id, name);
        Some(one.party_id)
    }

    /// The first wallet of a person, as `wallet.List` shows it to the engine.
    pub async fn wallet_of(&self, party: PartyId) -> Option<WalletId> {
        let request = ListRequest {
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
        listed.await.ok()?.wallets.first().map(|wallet| wallet.id)
    }

    fn facts(&self, wallet: &Wallet) -> Option<WalletFacts> {
        let owner = wallet
            .party_id
            .filter(|_| wallet.kind == WalletKind::Customer)?;
        let names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        let keys = BTreeMap::from([
            (
                pricing::Scope::Party,
                pricing::Code::parse(&owner.to_string()).ok()?,
            ),
            (
                pricing::Scope::Wallet,
                pricing::Code::parse(&wallet.id.to_string()).ok()?,
            ),
        ]);
        let places = pricing::Places {
            customer: Some(self.parts.home.clone()),
            outlet: None,
            seller: None,
        };
        let level = self.parts.levels.of(owner);
        let facts = level.map_or_else(pricing::Facts::default, |level| {
            pricing::Facts::default().with(pricing::CodeField::Level, level)
        });
        Some(WalletFacts {
            owner,
            number: wallet.number.as_str().to_owned(),
            name: names.get(&owner).cloned().unwrap_or_default(),
            // No assurance and no age of a phone can be read here yet: none is claimed.
            limits: pricing::LimitSide {
                facts,
                places,
                keys,
            },
        })
    }

    async fn read(&self, wallet: WalletId) -> Result<Option<WalletFacts>, DbError> {
        let admitted = self
            .call::<wallets::op::Get>()
            .ok_or(DbError::Unavailable)?;
        let mut ctx = context(&self.parts.engine, "movement").ok_or(DbError::Unavailable)?;
        let request = GetRequest { wallet_id: wallet };
        match self.parts.wallets.get(&mut ctx, &admitted, request).await {
            Ok(found) => Ok(self.facts(&found.wallet)),
            Err(Refusal::Passed(refused)) if is_unknown(&refused) => Ok(None),
            // Not known is not the same as not there.
            Err(_) => Err(DbError::Unavailable),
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
