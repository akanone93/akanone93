// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a person and of a wallet: death (WAL-070) and closing (WAL-080, WAL-081).

use std::collections::BTreeMap;

use kit_contract::{Code, EntityRef, Module};
use kit_db::{RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{PartyId, WalletId};

use crate::queries::{Close, CloseCheck, Find, Obstacles, PartyDeceased};
use crate::{
    About, Fault, WalletError, WalletEvent, WalletObstacle, WalletSides, WalletState,
    WalletStatusChanged, Wallets,
};

/// What other modules have tied to a wallet (their `WalletUse`).
pub trait Uses: Send + Sync {
    /// Every use of the wallet. An error when not every module has answered: then nobody knows
    /// whether the wallet is free, and it stays open. `closing` is the module that asks for the
    /// closing: it ends what it has tied itself and is not asked about it.
    fn of(
        &self,
        wallet: WalletId,
        closing: Option<Module>,
    ) -> Work<'_, Vec<WalletObstacle>, GeneralError>;
}

/// Until the uses are connected nobody can tell that a wallet is free.
pub(crate) struct NoUses;

impl Uses for NoUses {
    fn of(&self, _: WalletId, _: Option<Module>) -> Work<'_, Vec<WalletObstacle>, GeneralError> {
        Box::pin(core::future::ready(Err(GeneralError::FeatureDisabled)))
    }
}

/// What was tied to some wallets when the other modules were asked, before the transaction
/// that closes them: no module is asked inside one (`ARC-024`).
#[derive(Debug, Default)]
pub struct Ties(BTreeMap<WalletId, Vec<WalletObstacle>>);

impl Ties {
    /// The uses of one of these wallets. One that nobody was asked about has come since, and
    /// is asked about in the next attempt.
    pub(crate) fn of(&self, wallet: WalletId) -> Result<&[WalletObstacle], Fault> {
        let found = self.0.get(&wallet).map(Vec::as_slice);
        found.ok_or(Fault::General(GeneralError::ChangedMeanwhile))
    }
}

fn obstacle(kind: &str, hold: Option<RowId>) -> Result<WalletObstacle, Fault> {
    let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged("code"));
    let reference = match hold {
        Some(row) => {
            let id = kit_ids::HoldId::from_bytes(*row.as_bytes());
            let id = id.map_err(|_| Fault::Damaged("id"))?;
            Some(EntityRef::parse(&id.to_string()).map_err(|_| Fault::Damaged("entity"))?)
        }
        None => None,
    };
    let next = if kind == "hold" {
        "payment/wait"
    } else {
        "support/contact"
    };
    Ok(WalletObstacle {
        kind: code(kind)?,
        reference,
        next_step: code(next)?,
    })
}

impl Wallets {
    /// What the party module tells when a person has died: outgoing money of the wallets of
    /// this person is blocked for good and the rights in wallets of others end (`WAL-070`).
    /// Returns how many wallets were blocked; a repeat blocks none.
    ///
    /// # Errors
    /// Those of the database; the refusal while a stop order covers the person.
    pub async fn party_deceased(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<usize, Fault> {
        let name = party.to_string();
        let about = About {
            party: Some(name.clone()),
            wallet: None,
            class: None,
        };
        self.not_stopped(tx, &about).await?;
        let survivor = self.settings.joint_survivor;
        let blocked = tx.all::<PartyDeceased>((&name, survivor)).await?;
        for (wallet, owner, was_restricted) in &blocked {
            let wallet_id = WalletId::from_bytes(*wallet.as_bytes());
            let wallet_id = wallet_id.map_err(|_| Fault::Damaged("id"))?;
            let old_state = if *was_restricted {
                WalletState::Restricted
            } else {
                WalletState::Active
            };
            let sides = self.blocked_sides(tx, *wallet).await?;
            let event = WalletStatusChanged {
                wallet_id,
                party_id: PartyId::parse(owner).ok(),
                old_state,
                new_state: WalletState::Restricted,
                blocked_sides: sides.unwrap_or(WalletSides::Outgoing),
                reason_class: Some(Code::parse("deceased").map_err(|_| Fault::Damaged("code"))?),
                next_step: None,
            };
            self.tell(tx, wallet_id, WalletEvent::StatusChanged(event))
                .await?;
        }
        Ok(blocked.len())
    }

    /// What the other modules have tied to these wallets now. Never called inside a transaction.
    ///
    /// # Errors
    /// Those of [`Uses`]: a module that does not answer is no module that uses nothing.
    pub async fn ties(
        &self,
        wallets: &[WalletId],
        closing: Option<Module>,
    ) -> Result<Ties, GeneralError> {
        let mut all = BTreeMap::new();
        for wallet in wallets {
            all.insert(*wallet, self.uses.of(*wallet, closing).await?);
        }
        Ok(Ties(all))
    }

    /// Closes an empty wallet at the state `etag`, with what was found tied to it. The wallet is locked first, so money that
    /// arrives at the same time is either booked before and refuses the closing, or finds the
    /// wallet closed (`WAL-081`).
    ///
    /// # Errors
    /// `NotFound`; `ChangedMeanwhile`; `WalletInUse` with every obstacle; `WLT-1010` of the
    /// ledger if money is left.
    pub async fn close(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        etag: i64,
        reason: &Code,
        ties: &Ties,
    ) -> Result<(), Fault> {
        let id = RowId::new(wallet.to_bytes());
        self.not_reduced(tx).await?;
        self.wallet_not_stopped(tx, wallet).await?;
        match tx.optional::<CloseCheck>((id, etag)).await? {
            Some((word,)) if word == "done" => {}
            Some((word,)) if word == "changed" => {
                return Err(Fault::General(GeneralError::ChangedMeanwhile));
            }
            Some((word,)) if word == "not_found" => return Err(Fault::not_found()),
            _ => return Err(Fault::Damaged("answer")),
        }
        let mut obstacles = ties.of(wallet)?.to_vec();
        let mut blocking = !obstacles.is_empty();
        for (kind, hold) in tx.all::<Obstacles>((id,)).await? {
            blocking |= kind != "hold";
            obstacles.push(obstacle(&kind, hold)?);
        }
        let empty = self.balance(tx, wallet).await?.booked.minor_units() == 0;
        if blocking || (empty && !obstacles.is_empty()) {
            return Err(WalletError::WalletInUse { obstacles }.into());
        }
        let found = tx.optional::<Find>((&[id],)).await?;
        let (_, _, _, owner, _, _, _, _, account) = found.ok_or_else(Fault::not_found)?;
        let account = account.ok_or(Fault::Damaged("account"))?;
        let party = PartyId::parse(&owner).ok();
        // The ledger refuses before it writes anything if money is left.
        self.close_account_of(tx, wallet, party, account, reason.as_str())
            .await?;
        match tx.optional::<Close>((id,)).await? {
            Some((word,)) if word == "done" => Ok(()),
            _ => Err(Fault::Damaged("closing")),
        }
    }
}
