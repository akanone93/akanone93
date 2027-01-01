// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money between the own wallet of a customer and an own savings goal (movement.md §15.7).
//!
//! A goal is no wallet of a customer for anything else: the directory does not know it, so that
//! no transfer takes money past the lock of a goal. Only `savings` starts these two types, which
//! knows when a goal may be opened, and the database lets the money of a goal go only to wallets
//! of the same owner.

use kit_contract::Module;
use kit_db::Tx;
use kit_ids::{PartyId, WalletId};
use kit_money::Money;
use wallets::WalletKind;

use crate::MovementError;
use crate::engine::{Asker, Engine, Fault, Receiver};
use crate::ports::WalletFacts;

/// Money put into a goal.
pub(crate) const INTO: &str = "savings_contribution";
/// Money taken out of a goal.
pub(crate) const OUT_OF: &str = "savings_withdrawal";

/// Whether the money of this type goes into a goal; nothing for every other type.
pub(crate) fn direction(movement_type: &str) -> Option<bool> {
    match movement_type {
        INTO => Some(true),
        OUT_OF => Some(false),
        _ => None,
    }
}

/// Whether this asker may start the type: only through `savings`, with the customer or with a
/// mandate of the customer.
pub(crate) fn startable(movement_type: &str, asker: &Asker) -> bool {
    direction(movement_type).is_some() && asker.via == Some(Module::Savings.name())
}

impl Engine {
    /// Source and destination of money into or out of a goal. What limits and names count by is
    /// known of the wallet of the customer and holds for the goal too.
    pub(crate) async fn goal_ends(
        &self,
        tx: &mut Tx<'_>,
        into: bool,
        party: PartyId,
        (source, destination): (WalletId, WalletId),
    ) -> Result<(Money, WalletFacts, Receiver), Fault> {
        if source == destination {
            return Err(MovementError::SameEndpoint.into());
        }
        let from = self.holding(tx, party, source, true).await?;
        let to = self.holding(tx, party, destination, false).await?;
        let (gives, takes, own) = if into {
            (WalletKind::Customer, WalletKind::Pot, source)
        } else {
            (WalletKind::Pot, WalletKind::Customer, destination)
        };
        if from.kind != gives {
            return Err(MovementError::SourceNotUsable.into());
        }
        if to.kind != takes {
            return Err(MovementError::DestinationNotUsable.into());
        }
        let wallets = &self.parts.wallets;
        let paying = wallets.number(tx, source).await?;
        let receiving = wallets.number(tx, destination).await?;
        let known = self.parts.directory.wallet(tx, own).await?;
        // A joint wallet of somebody else is no own one, though this person holds it.
        let known = known.filter(|known| known.owner == party);
        let known = known.ok_or(if into {
            MovementError::SourceNotUsable
        } else {
            MovementError::DestinationNotUsable
        })?;
        if !crate::content::is_name(&known.name) || !crate::content::is_name(&receiving) {
            return Err(Fault::Damaged("name"));
        }
        let receiver = Receiver {
            owner: party,
            account: receiving.clone(),
            name: known.name.clone(),
            counterparty: receiving,
            limits: Some(known.limits.clone()),
        };
        let payer = if into {
            known
        } else {
            WalletFacts {
                number: paying,
                holders: vec![party],
                all_sign: false,
                ..known
            }
        };
        Ok((from.available, payer, receiver))
    }
}
