// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The facts of a wallet, from the module `wallets`.

use std::collections::BTreeMap;

use kit_db::{DbError, Tx, Work};
use kit_ids::WalletId;
use movement::{Directory, WalletFacts};
use pricing_limits::{Code, CodeField, Facts, LimitSide, Places, Scope};
use wallets::Wallets;

/// The level of a customer does not reach this program yet: each one counts as the lowest
/// level above the unidentified one, never as a higher one.
const LEVEL: &str = "level1";

pub(crate) struct OfWallets {
    pub(crate) wallets: Wallets,
    /// The home country, in which every customer counts as resident.
    pub(crate) country: Code,
}

impl Directory for OfWallets {
    fn wallet<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError> {
        Box::pin(async move {
            let Some(found) = self.wallets.customer_facts(tx, wallet).await? else {
                return Ok(None);
            };
            let (Ok(level), Ok(party), Ok(own)) = (
                Code::parse(LEVEL),
                Code::parse(&found.owner.to_string()),
                Code::parse(&wallet.to_string()),
            ) else {
                return Ok(None);
            };
            let places = Places {
                customer: Some(self.country.clone()),
                outlet: None,
                seller: None,
            };
            Ok(Some(WalletFacts {
                owner: found.owner,
                // The engine holds no personal data: the number stands for the name.
                name: found.number.clone(),
                number: found.number,
                holders: found.holders,
                all_sign: found.all_sign,
                limits: LimitSide {
                    facts: Facts::default().with(CodeField::Level, level),
                    places,
                    keys: BTreeMap::from([(Scope::Party, party), (Scope::Wallet, own)]),
                },
            }))
        })
    }
}
