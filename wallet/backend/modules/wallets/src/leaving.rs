// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A person who leaves (WAL-082) and money that comes back for a closed wallet (WAL-083).

use kit_contract::shared::closure::{Obligation, ObligationKind};
use kit_contract::{Code, EntityRef, UuidText};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{HoldId, JournalId, MovementId, PartyId, WalletId};

use crate::endings::Ties;
use crate::moved::uuid_text;
use crate::queries::{CloseLeaving, LockOf, Obligations, Owned, ReturnedToClosed};
use crate::unclaimed_rows::{damaged, wallet_id};
use crate::{Fault, WalletError, WalletObstacle, Wallets};

fn obligation(kind: &str, item: RowId) -> Result<Obligation, Fault> {
    let entity = |text: String| EntityRef::parse(&text).map_err(|_| damaged());
    let wallet = || entity(wallet_id(item)?.to_string()).map(Some);
    let (kind, reference, action) = match kind {
        "balance" => (ObligationKind::Balance, wallet()?, "transfer.Prepare"),
        "hold" => {
            let hold = HoldId::from_bytes(*item.as_bytes()).map_err(|_| damaged())?;
            let hold = Some(entity(hold.to_string())?);
            (ObligationKind::PendingPayment, hold, "wait")
        }
        "restriction" => (ObligationKind::Other, wallet()?, "support/contact"),
        "joint" | "holder" => (ObligationKind::Other, wallet()?, "wallet.SetHolders"),
        "unclaimed" => (ObligationKind::Balance, None, "wallet.Claim"),
        _ => return Err(damaged()),
    };
    Ok(Obligation {
        kind,
        reference,
        action: Code::parse(action).map_err(|_| damaged())?,
    })
}

/// A use of a wallet as something that keeps its owner.
fn tied(use_of: WalletObstacle) -> Obligation {
    Obligation {
        kind: match use_of.kind.as_str() {
            "card" => ObligationKind::Card,
            "loan" => ObligationKind::Loan,
            "group" => ObligationKind::Group,
            _ => ObligationKind::Other,
        },
        reference: use_of.reference,
        action: use_of.next_step,
    }
}

impl Wallets {
    /// What the other modules have tied to the open wallets of a person now.
    ///
    /// # Errors
    /// While the uses are unknown: never an empty list.
    pub(crate) async fn ties_of(&self, ctx: &mut Context, party: PartyId) -> Result<Ties, Fault> {
        let name = party.to_string();
        let owned = ctx
            .read_boxed(|rx| {
                let name = &name;
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Owned>((name,)).await?) })
            })
            .await?;
        let wallets = owned.into_iter().map(|(wallet,)| wallet_id(wallet));
        let wallets = wallets.collect::<Result<Vec<_>, _>>()?;
        self.ties(&wallets, None).await.map_err(Fault::General)
    }

    /// What is to be settled before the person can leave: in the wallets and, for each wallet,
    /// what other modules have tied to it.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for a wallet that was opened since the other modules were asked.
    pub async fn obligations(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        ties: &Ties,
    ) -> Result<Vec<Obligation>, Fault> {
        let name = party.to_string();
        let mut all = Vec::new();
        for (kind, item) in tx.all::<Obligations>((&name,)).await? {
            let (kind, item) = (kind.ok_or_else(damaged)?, item.ok_or_else(damaged)?);
            all.push(obligation(&kind, item)?);
        }
        for (wallet,) in tx.all::<Owned>((&name,)).await? {
            all.extend(ties.of(wallet_id(wallet)?)?.iter().cloned().map(tied));
        }
        Ok(all)
    }

    /// Closes every wallet of a person who leaves, all in this transaction: all or none. A
    /// repeat closes what is still open. Returns how many.
    ///
    /// # Errors
    /// `ReducedService` in `safe`; `WalletInUse` with everything but money; `WLT-1010` of the
    /// ledger if money is left; `ChangedMeanwhile` for a wallet that was opened since the other
    /// modules were asked.
    pub async fn close_all(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        ties: &Ties,
    ) -> Result<usize, Fault> {
        self.not_reduced(tx).await?;
        let locked = tx.all::<LockOf>((&party.to_string(),)).await?;
        let mut obstacles = Vec::new();
        for one in self.obligations(tx, party, ties).await? {
            // The ledger says that money is left, with its own code.
            if one.kind == ObligationKind::Balance && one.action.as_str() != "wallet.Claim" {
                continue;
            }
            let kind = if one.action.as_str() == "wallet.Claim" {
                "unclaimed"
            } else {
                "obligation"
            };
            obstacles.push(WalletObstacle {
                kind: Code::parse(kind).map_err(|_| damaged())?,
                reference: one.reference,
                next_step: one.action,
            });
        }
        if !obstacles.is_empty() {
            return Err(WalletError::WalletInUse { obstacles }.into());
        }
        let mut closed = 0_usize;
        for (wallet, account) in locked {
            let row = wallet.ok_or_else(damaged)?;
            let wallet = wallet_id(row)?;
            self.wallet_not_stopped(tx, wallet).await?;
            let account = account.ok_or_else(damaged)?;
            self.close_account_of(tx, wallet, Some(party), account, "closure")
                .await?;
            match tx.optional::<CloseLeaving>((row,)).await? {
                Some((Some(word),)) if word == "done" => closed = closed.saturating_add(1),
                _ => return Err(damaged()),
            }
        }
        Ok(closed)
    }

    /// Takes money that came back for a closed wallet of a person, booked into `2600` by the
    /// movement `movement`, as an item of unclaimed money (`MOV-045`, `WAL-083`). A repeat
    /// returns the same item.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for a wallet that is not closed or a journal that does not fit.
    pub async fn returned_money(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        movement: MovementId,
        journal: JournalId,
    ) -> Result<UuidText, Fault> {
        let params = (
            RowId::new(wallet.to_bytes()),
            RowId::new(journal.to_bytes()),
            RowId::new(movement.to_bytes()),
        );
        let answer = tx.optional::<ReturnedToClosed>(params).await?;
        match answer {
            Some((Some(word), Some(item))) if word == "done" || word == "before" => {
                uuid_text(&item)
            }
            _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
        }
    }
}
