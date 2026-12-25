// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A joint wallet whose holders all have to confirm (`WAL-041`, `MOV-052`). The other holders
//! are named with the quote; each sees the same content and decides with
//! `movement.DecideApproval`. Who holds the wallet and how it signs is read again before the
//! booking: a confirmation counts only of who still holds it, and a holder who has not
//! confirmed stops it. The wallet checks the same once more under its own lock.

use std::collections::BTreeSet;

use kit_contract::KeptApproval;
use kit_db::Tx;
use kit_ids::{ApprovalId, PartyId};
use wallets::WalletError;

use crate::engine::{Fault, row};
use crate::ports::WalletFacts;
use crate::queries::{Approvers, Confirmations, Need};
use crate::stored::Stored;
use crate::{Engine, MovementError};

/// The rule that all holders of a joint wallet confirm, as it stands in a quote.
pub(crate) const RULE: &str = "wallet.signing_all";

fn missing() -> Fault {
    wallets::Fault::from(WalletError::HolderApprovalMissing).into()
}

fn party(text: &str) -> Result<PartyId, Fault> {
    PartyId::parse(text).map_err(|_| Fault::Damaged("party"))
}

/// The other holders who have to confirm a debit of this wallet by this payer; none if one
/// confirmation is enough. An answer without the payer among the holders is not believed.
pub(crate) fn others(facts: &WalletFacts, payer: PartyId) -> Result<Vec<PartyId>, Fault> {
    if !facts.all_sign {
        return Ok(Vec::new());
    }
    let all: BTreeSet<PartyId> = facts.holders.iter().copied().collect();
    if !all.contains(&payer) {
        return Err(MovementError::SourceNotUsable.into());
    }
    Ok(all.into_iter().filter(|one| *one != payer).collect())
}

impl Engine {
    /// The rule, the end and the named holders of a quote that needs further persons.
    pub(crate) async fn need(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<Option<(String, i64, Vec<PartyId>)>, Fault> {
        let quote = stored.movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let need = tx.optional::<Need>((row(quote.to_bytes()),)).await?;
        let Some((rule, until, named)) = need else {
            return Ok(None);
        };
        let named = named
            .iter()
            .map(|one| party(one))
            .collect::<Result<_, _>>()?;
        Ok(Some((rule, until, named)))
    }

    /// Before the booking: everybody who has to hold the wallet and to confirm does so now.
    pub(crate) async fn holders_agree(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        from: &WalletFacts,
    ) -> Result<(), Fault> {
        let id = row(stored.movement.movement_id.to_bytes());
        let approvers = tx.all::<Approvers>((id,)).await?;
        let approvers = approvers
            .iter()
            .map(|(one,)| party(one))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let holders: BTreeSet<PartyId> = from.holders.iter().copied().collect();
        let named = self.need(tx, stored).await?;
        if let Some((_, until, named)) = named.filter(|need| !need.2.is_empty()) {
            if self.now() >= until {
                return Err(MovementError::ApprovalInvalid.into());
            }
            let held =
                holders.contains(&stored.party) && named.iter().all(|one| holders.contains(one));
            if !held {
                return Err(missing());
            }
        }
        let waiting_for = others(from, stored.party)?;
        if waiting_for.iter().any(|one| !approvers.contains(one)) {
            return Err(missing());
        }
        Ok(())
    }

    /// The confirmations that the movement keeps where all holders had to confirm, as the
    /// wallet is told them: the payer first, then each approver. None for any other movement.
    pub(crate) async fn confirmations(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<Vec<KeptApproval>, Fault> {
        let need = self.need(tx, stored).await?;
        if need.is_none_or(|(_, _, named)| named.is_empty()) {
            return Ok(Vec::new());
        }
        let id = stored.movement.movement_id;
        let rows = tx.all::<Confirmations>((row(id.to_bytes()),)).await?;
        rows.into_iter()
            .map(|(who, approval, content)| {
                Ok(KeptApproval {
                    party: party(&who)?,
                    approval: ApprovalId::from_bytes(*approval.as_bytes())
                        .map_err(|_| Fault::Damaged("approval"))?,
                    content: *content.as_bytes(),
                })
            })
            .collect()
    }
}
