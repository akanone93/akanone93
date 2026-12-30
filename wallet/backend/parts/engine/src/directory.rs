// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The facts of a wallet, from the module `wallets`.

use std::collections::BTreeMap;
use std::sync::Arc;

use kit_db::{Cause, Context, DbError, Tx, Work};
use kit_flow::{Boundary, Moment};
use kit_ids::WalletId;
use movement::{Directory, WalletFacts};
use pricing_limits::{Code, CodeField, Facts, LimitSide, Places, Scope};
use wallets::Wallets;

use crate::people::People;

pub(crate) struct OfWallets {
    pub(crate) wallets: Wallets,
    /// The home country, in which every customer counts as resident: no operation gives the
    /// engine a residence.
    pub(crate) country: Code,
    pub(crate) people: Arc<People>,
}

impl Directory for OfWallets {
    fn learn<'a>(
        &'a self,
        ctx: &'a mut Context,
        purpose: &'a str,
        wallets: &'a [WalletId],
    ) -> Work<'a, (), DbError> {
        Box::pin(async move {
            for &wallet in wallets {
                let cause = Cause::operation("movement.Get");
                let wallets = &self.wallets;
                self.people.boundaries.step_boundary(Boundary::new(
                    "engine.Learn",
                    "owner",
                    Moment::BeforeChange,
                ));
                let found = ctx
                    .transaction_boxed(cause, |tx| {
                        Box::pin(async move { wallets.customer_facts(tx, wallet).await })
                    })
                    .await?;
                if let Some(found) = found {
                    self.people.learn(found.owner, purpose).await;
                }
            }
            Ok(())
        })
    }

    fn wallet<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError> {
        Box::pin(async move {
            let Some(found) = self.wallets.customer_facts(tx, wallet).await? else {
                return Ok(None);
            };
            // No answer is `level0`, with which nothing is allowed.
            let Some(known) = self.people.known(found.owner) else {
                return Ok(None);
            };
            let (Ok(level), Ok(party), Ok(own)) = (
                Code::parse(&format!("level{}", known.level)),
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
                // The masked name; where there is none, the number.
                name: known.name.unwrap_or_else(|| found.number.clone()),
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
