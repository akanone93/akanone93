// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stop orders (WAL-036). The module only asks; it has no way to end one.

use kit_db::{DbError, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::WalletId;

use crate::{Fault, Wallets};

/// What a change is about. The implementation knows its cell and that this is `wallet`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    /// The person or other owner, if the change has one.
    pub party: Option<String>,
    /// The wallet, if there is one already.
    pub wallet: Option<WalletId>,
    /// The kind of the wallet.
    pub class: Option<String>,
}

/// Whether a signed stop order holds for a person, a wallet, a class or the cell.
pub trait Stops: Send + Sync {
    /// `Some(false)` only when it is certain that none does. No answer counts as stopped.
    fn holds<'t>(&'t self, tx: &'t mut Tx<'_>, about: &'t About)
    -> Work<'t, Option<bool>, DbError>;
}

impl Wallets {
    /// Refuses with `WLT-0018` unless it is certain that nothing is stopped.
    pub(crate) async fn not_stopped(&self, tx: &mut Tx<'_>, about: &About) -> Result<(), Fault> {
        match self.stops.holds(tx, about).await? {
            Some(false) => Ok(()),
            _ => Err(Fault::General(GeneralError::StoppedForSafety)),
        }
    }

    /// Refuses a round of a sweep that holds a stopped wallet and notes each of them, so that
    /// the next round passes by them.
    pub(crate) async fn round_not_stopped(
        &self,
        tx: &mut Tx<'_>,
        round: &[RowId],
        skip: &mut Vec<RowId>,
    ) -> Result<(), Fault> {
        let before = skip.len();
        for row in round {
            let wallet = WalletId::from_bytes(*row.as_bytes());
            let wallet = wallet.map_err(|_| Fault::Damaged("id"))?;
            match self.wallet_not_stopped(tx, wallet).await {
                Ok(()) => {}
                Err(Fault::General(GeneralError::StoppedForSafety)) => skip.push(*row),
                Err(fault) => return Err(fault),
            }
        }
        if skip.len() == before {
            return Ok(());
        }
        Err(Fault::General(GeneralError::StoppedForSafety))
    }

    /// The same for a wallet that exists, with its owner and kind.
    pub(crate) async fn wallet_not_stopped(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
    ) -> Result<(), Fault> {
        let row = self.find(tx, RowId::new(wallet.to_bytes())).await?;
        let about = About {
            party: Some(row.owner),
            wallet: Some(wallet),
            class: Some(row.kind),
        };
        self.not_stopped(tx, &about).await
    }
}
