// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a payment that cannot be refused needs of a wallet: how much it can take, and the
//! account on which the rest stands.

use kit_contract::{Code, EntityRef};
use kit_db::Tx;
use kit_ids::WalletId;
use kit_money::{Currency, Money};
use ledger::{LedgerAccountPolicy, OpenAccountRequest};

use crate::moved::of;
use crate::{Fault, WalletSides, Wallets};

/// What a wallet can give and what it keeps back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spendable {
    /// What can be taken now.
    pub free: Money,
    /// What is available and still not taken: all of it while no money may leave, else the
    /// smallest balance of a wallet.
    pub kept: Money,
}

impl Wallets {
    /// What can be taken from the wallet without a refusal. Held money is in neither part.
    ///
    /// # Errors
    /// `NotFound`.
    pub async fn spendable(&self, tx: &mut Tx<'_>, wallet: WalletId) -> Result<Spendable, Fault> {
        let balance = self.balance(tx, wallet).await?;
        let currency = balance.available.currency();
        let available = balance.available.minor_units().max(0);
        let blocked = matches!(
            balance.blocked_sides,
            WalletSides::Outgoing | WalletSides::Both
        );
        let kept = if blocked {
            available
        } else {
            of(&self.settings.minimum, currency).clamp(0, available)
        };
        Ok(Spendable {
            free: Money::new(currency, available.saturating_sub(kept)),
            kept: Money::new(currency, kept),
        })
    }

    /// Opens the account of what this owner owes (`1320`) or was given for a time (`1330`), or
    /// finds it. It never goes below zero, so nothing is taken back twice.
    ///
    /// # Errors
    /// `InvalidRequest` for any other code.
    pub async fn open_owed(
        &self,
        tx: &mut Tx<'_>,
        account: &str,
        owner: &EntityRef,
        currency: Currency,
    ) -> Result<(), Fault> {
        if !matches!(account, "1320" | "1330") {
            return Err(Fault::invalid("code"));
        }
        let request = OpenAccountRequest {
            code: Code::parse(account).map_err(|_| Fault::invalid("code"))?,
            currency,
            owner_ref: Some(owner.clone()),
            policy: Some(LedgerAccountPolicy::NoOverdraft),
            overdraft_limit: None,
            busy: false,
        };
        self.ledger.open_account(tx, &request).await?;
        Ok(())
    }
}
