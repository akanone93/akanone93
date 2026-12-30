// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who money that comes in is for: the receiver that the network names, or for a `return` the
//! source of the movement that the network reference leads to (MOV-045). The database links the
//! two and holds the sum of what is given back under what the receiver got (MOV-044).

use kit_db::{DbError, Tx};
use kit_ids::{MovementId, MovementReference, PartyId, WalletId};

use crate::engine::{Fault, row};
use crate::journal::invalid;
use crate::queries::{LinkReturn, LockReturn, OriginalOf, ReceivePayment};
use crate::receiving::Decision;
use crate::stored::Stored;
use crate::{Arrival, Engine, WalletFacts};

/// The type of money that a network gives back.
pub(crate) const RETURN: &str = "return";

/// The reference that stands for the receiver of a stored arrival: for a `return` the one of the
/// original, so a second report with another original is a conflict and not a repeat.
fn receiver_of(arrival: &Arrival) -> &str {
    if arrival.movement_type == RETURN {
        arrival.original_ref.as_deref().unwrap_or_default()
    } else {
        &arrival.to
    }
}

impl Engine {
    /// The wallet that the money is for, and its owner; nothing if there is none.
    async fn receiver_of_arrival(
        &self,
        tx: &mut Tx<'_>,
        arrival: &Arrival,
    ) -> Result<Option<(WalletId, PartyId)>, Fault> {
        if arrival.movement_type != RETURN {
            let number = arrival.to.as_str();
            let Some(named) = self.arrivals()?.named(tx, number).await? else {
                return Ok(None);
            };
            let facts = self.facts(tx, named.wallet, number).await?;
            return Ok(facts.map(|facts| (named.wallet, facts.owner)));
        }
        let Some(original) = arrival.original_ref.as_deref() else {
            return Ok(None);
        };
        let found = tx
            .optional::<OriginalOf>((&arrival.connector, original))
            .await?;
        let Some((_, source, _, _)) = found else {
            return Ok(None);
        };
        let source = WalletId::from_bytes(*source.as_bytes()).map_err(|_| invalid())?;
        let facts = self.parts.directory.wallet(tx, source).await?;
        Ok(facts.map(|facts| (source, facts.owner)))
    }

    /// Stores the reference of the network once, and for a `return` its original.
    pub(crate) async fn keep_arrival(
        &self,
        tx: &mut Tx<'_>,
        arrival: &Arrival,
        signed: &str,
    ) -> Result<(MovementId, bool), Fault> {
        let receiver = self.receiver_of_arrival(tx, arrival).await?;
        let id = MovementId::new(&*self.parts.clock, &*self.parts.random);
        let source = MovementId::new(&*self.parts.clock, &*self.parts.random);
        // Without a receiver the movement itself stands where a wallet and a person would.
        let nobody = PartyId::from_bytes(id.to_bytes()).map_err(|_| invalid())?;
        let (to, party) = match receiver {
            Some((wallet, owner)) => (row(wallet.to_bytes()), owner),
            None => (row(id.to_bytes()), nobody),
        };
        let reference = MovementReference::new(&*self.parts.random).to_string();
        let party = party.to_string();
        let kept = tx
            .optional::<ReceivePayment>((
                row(id.to_bytes()),
                row(source.to_bytes()),
                to,
                &reference,
                &arrival.movement_type,
                &arrival.connector,
                &arrival.network_ref,
                receiver_of(arrival),
                &party,
                arrival.amount.currency().code(),
                arrival.amount.minor_units(),
                signed,
                self.now(),
            ))
            .await?;
        let Some((outcome, found)) = kept else {
            return Err(Fault::Damaged("movement"));
        };
        let found = MovementId::from_bytes(*found.as_bytes()).map_err(|_| invalid())?;
        if outcome == "stored"
            && arrival.movement_type == RETURN
            && let Some(original) = arrival.original_ref.as_deref()
        {
            // No original, or not one in this currency and wallet: nothing is linked.
            tx.optional::<LinkReturn>((row(found.to_bytes()), original))
                .await?;
        }
        Ok((found, outcome == "conflict"))
    }

    /// The number of the wallet that the arrival may be credited to, or why there is none.
    pub(crate) async fn receiver_number(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        arrival: &Arrival,
        before: Option<(Decision, Option<&'static str>)>,
    ) -> Result<Result<String, &'static str>, Fault> {
        if arrival.movement_type != RETURN {
            return Ok(Ok(arrival.to.clone()));
        }
        let id = row(stored.movement.movement_id.to_bytes());
        let Some((fits,)) = tx.optional::<LockReturn>((id,)).await? else {
            return Ok(Err("receiver"));
        };
        // What is counted already stands in the sum.
        let counted = matches!(before, Some((Decision::Credit | Decision::Unclaimed, _)));
        if !counted && !fits {
            return Ok(Err("above"));
        }
        let wallet = WalletId::from_bytes(*stored.destination.as_bytes()).map_err(|_| invalid())?;
        let facts = self.parts.directory.wallet(tx, wallet).await?;
        Ok(facts.map(|facts| facts.number).ok_or("receiver"))
    }

    /// The facts of the wallet, only if it is the one with this number.
    pub(crate) async fn facts(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        number: &str,
    ) -> Result<Option<WalletFacts>, DbError> {
        let facts = self.parts.directory.wallet(tx, wallet).await?;
        Ok(facts.filter(|facts| facts.number == number))
    }
}
