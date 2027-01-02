// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the engine of movements reads of the wallet of a customer.

use kit_db::{RowId, Tx};
use kit_ids::{OutletId, PartyId, WalletId};

use crate::Wallets;
use crate::queries::{Find, Holders};

/// The wallet of a customer as a movement needs it.
#[derive(Debug, Clone)]
pub struct CustomerFacts {
    /// The customer to whom it belongs.
    pub owner: PartyId,
    /// The number of the wallet.
    pub number: String,
    /// The owner and every joint holder who holds it now.
    pub holders: Vec<PartyId>,
    /// Whether a debit needs the confirmation of every holder.
    pub all_sign: bool,
}

impl Wallets {
    /// The outlet whose float this active wallet is; nothing for every other wallet, and for the
    /// deposit of an agent, which pays nothing.
    ///
    /// # Errors
    /// A failure of the database.
    pub async fn outlet_of(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
    ) -> Result<Option<OutletId>, kit_db::DbError> {
        let id = RowId::new(wallet.to_bytes());
        let found = tx.optional::<Find>((&[id],)).await?;
        let found = found.filter(|(_, kind, purpose, .., state, _, _)| {
            (kind.as_str(), purpose.as_str(), state.as_str()) == ("agent_float", "float", "active")
        });
        Ok(found.and_then(|one| OutletId::parse(&one.3).ok()))
    }

    /// The facts of the active wallet of a customer; nothing for every other wallet.
    ///
    /// # Errors
    /// A failure of the database.
    pub async fn customer_facts(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
    ) -> Result<Option<CustomerFacts>, kit_db::DbError> {
        let id = RowId::new(wallet.to_bytes());
        let found = tx.optional::<Find>((&[id],)).await?;
        let Some((_, kind, _, owner, _, number, state, signing, _)) = found else {
            return Ok(None);
        };
        let held = tx.all::<Holders>((id,)).await?;
        let holders = held
            .into_iter()
            .filter(|(_, right, _, state, ..)| state == "active" && right != "guardian")
            .map(|(party, ..)| PartyId::parse(&party).ok());
        let holders: Option<Vec<PartyId>> = holders.collect();
        let (Ok(owner), Some(holders)) = (PartyId::parse(&owner), holders) else {
            return Ok(None);
        };
        Ok(
            (kind == "customer" && state == "active").then(|| CustomerFacts {
                owner,
                number,
                holders,
                all_sign: signing == "all",
            }),
        )
    }
}
