// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the ledger and the wallets of this program say to `settlement`. They share its database,
//! so nothing crosses the network; each question reads one state.

use core::time::Duration;
use std::sync::Arc;

use kit_contract::{Code, EntityRef};
use kit_db::{Cause, Context, Database};
use kit_ids::Random;
use kit_money::Currency;
use kit_program::part::context_for;
use ledger::{GetBalancesRequest, Ledger, ListAccountsRequest};
use settlement::{Balances, NoAnswer, Own};
use wallets::Wallets;

/// The accounts of a party that settlement asks for: reserve and debt.
const RESERVE: &str = "2220";
const DEBT: &str = "1320";
/// The longest that settlement waits for its own database.
const PATIENCE: Duration = Duration::from_secs(5);

/// The books that stand in the same database as `settlement`.
#[derive(Clone)]
pub struct Holdings {
    /// The database, signed in as the program.
    pub database: Database,
    /// Random numbers of the program.
    pub random: Arc<dyn Random>,
    /// The ledger.
    pub ledger: Ledger,
    /// The wallets over it.
    pub wallets: Wallets,
}

/// Why a question has no answer; the caller learns no more than that.
struct Silent;

impl<E: core::error::Error> From<E> for Silent {
    fn from(_: E) -> Self {
        Self
    }
}

impl Holdings {
    fn context(&self) -> Result<Context, NoAnswer> {
        let random = self.random.as_ref();
        context_for(&self.database, random, "settlement", PATIENCE).ok_or(NoAnswer)
    }

    /// Reserve and debt of a party. An account that was never opened holds nothing; more than one
    /// of a kind is no answer, because nobody could say which one counts.
    pub(crate) async fn balances(
        &self,
        party_id: &str,
        currency: &str,
    ) -> Result<Balances, NoAnswer> {
        let owner = EntityRef::parse(party_id).map_err(|_| NoAnswer)?;
        let currency = Currency::parse(currency).map_err(|_| NoAnswer)?;
        let mut ctx = self.context()?;
        let ledger = &self.ledger;
        let read = ctx.read_boxed(|rx| {
            let owner = owner.clone();
            Box::pin(async move {
                let mut found = [0_i64; 2];
                for (code, held) in [RESERVE, DEBT].into_iter().zip(&mut found) {
                    let request = ListAccountsRequest {
                        code: Some(Code::parse(code).map_err(|_| Silent)?),
                        class: None,
                        owner_ref: Some(owner.clone()),
                        currency: Some(currency),
                        status: None,
                        page_size: Some(100),
                        page_token: None,
                        order_by: None,
                    };
                    let listed = ledger.list_accounts(&mut *rx, &request).await?;
                    if listed.next_page_token.is_some() {
                        return Err(Silent);
                    }
                    // A closed account is empty; a new one may have been opened beside it.
                    let open = listed.accounts.iter().filter(|a| a.closed_at.is_none());
                    let account_ids: Vec<_> = open.map(|account| account.id).collect();
                    match account_ids.len() {
                        0 => {}
                        1 => {
                            let request = GetBalancesRequest { account_ids };
                            let balances = ledger.get_balances(&mut *rx, &request).await?.balances;
                            let balance = balances.first().ok_or(Silent)?;
                            *held = balance.booked.minor_units();
                        }
                        _ => return Err(Silent),
                    }
                }
                let [reserve, debt] = found;
                Ok::<_, Silent>(Balances { reserve, debt })
            })
        });
        read.await.map_err(|_| NoAnswer)
    }

    /// The institution's own money by the last proof of the backing (`WAL-051`).
    pub(crate) async fn own_money(&self, currency: &str) -> Result<Own, NoAnswer> {
        let currency = Currency::parse(currency).map_err(|_| NoAnswer)?;
        let mut ctx = self.context()?;
        let wallets = &self.wallets;
        let cause = Cause::operation("settlement.own_money");
        let read = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { Ok::<_, Silent>(wallets.proven_own_money(tx, currency).await?) })
        });
        let (covered, own_money, proven_at) = read.await.map_err(|_| NoAnswer)?;
        Ok(Own {
            covered,
            own_money: own_money.minor_units(),
            proven_at,
        })
    }
}
