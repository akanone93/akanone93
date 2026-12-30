// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Several changes that are stored together or not at all.

use kit_contract::Code;
use kit_db::{RowId, Tx};
use kit_ids::HoldId;

use crate::intent::Intent;
use crate::posting::accounts_of;
use crate::queries::RefuseAll;
use crate::values::Key;
use crate::{
    Fault, HoldPlacement, Ledger, LedgerHoldExtension, LedgerHoldRelease, LedgerPosting,
    StoredHold, StoredJournal,
};

/// The most changes of one call.
const MOST: usize = 1000;

/// One change among several. `LedgerChange` of the interface has holds without `ending`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A journal.
    Posting(LedgerPosting),
    /// A new hold.
    Placement(HoldPlacement),
    /// An amount given back.
    Release(LedgerHoldRelease),
    /// A new end of a hold.
    Extension(LedgerHoldExtension),
}

/// The result of one change among several.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeResult {
    /// The stored journal.
    Journal(StoredJournal),
    /// The hold after the change.
    Hold(StoredHold),
}

impl Ledger {
    /// Stores several journals and hold changes in their order, all or none. A change of a
    /// hold gets the key of the intent with its place in the list, from 1: `<key>/1`.
    ///
    /// After a refusal the transaction of the caller cannot be completed any more, unless it
    /// was the first change.
    ///
    /// # Errors
    /// The refusal of the first change that is refused, and `InvalidRequest` for an empty
    /// list, more than 1,000 changes or a key that is too long.
    pub async fn post_all(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        changes: &[Change],
    ) -> Result<Vec<ChangeResult>, Fault> {
        if changes.is_empty() || changes.len() > MOST {
            return Err(Fault::invalid("changes"));
        }
        self.lock_all(tx, changes).await?;
        let mut results = Vec::with_capacity(changes.len());
        for (place, change) in (1_usize..).zip(changes) {
            let key = format!("{}/{place}", intent.key.as_str());
            let own = Intent {
                module: intent.module.clone(),
                key: Code::parse(&key).map_err(|_| Fault::invalid("key"))?,
            };
            match self.change(tx, &own, change).await {
                Ok(result) => results.push(result),
                Err(fault) if results.is_empty() => return Err(fault),
                Err(fault) => {
                    // The refusal of this query is the purpose; the first one is the answer.
                    let _refused = tx.optional::<RefuseAll>(()).await;
                    return Err(fault);
                }
            }
        }
        Ok(results)
    }

    async fn change(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        change: &Change,
    ) -> Result<ChangeResult, Fault> {
        Ok(match change {
            Change::Posting(posting) => ChangeResult::Journal(self.store(tx, posting).await?),
            Change::Placement(placement) => {
                ChangeResult::Hold(self.place(tx, intent, placement).await?.hold)
            }
            Change::Release(release) => {
                ChangeResult::Hold(self.release(tx, intent, release).await?.hold)
            }
            Change::Extension(extension) => {
                ChangeResult::Hold(self.extend(tx, intent, extension).await?)
            }
        })
    }

    /// Locks every account of every change at once, in the fixed order.
    async fn lock_all(&self, tx: &mut Tx<'_>, changes: &[Change]) -> Result<(), Fault> {
        let mut accounts: Vec<RowId> = Vec::new();
        let mut holds: Vec<HoldId> = Vec::new();
        for change in changes {
            match change {
                Change::Posting(posting) => accounts.extend(accounts_of(posting)),
                Change::Placement(placement) => accounts.push(placement.account_id.row()),
                Change::Release(release) => holds.push(release.hold_id),
                Change::Extension(extension) => holds.push(extension.hold_id),
            }
        }
        if !holds.is_empty() {
            accounts.extend(self.accounts_of_holds(tx, &holds).await?);
        }
        self.lock_rows(tx, &accounts).await
    }
}
