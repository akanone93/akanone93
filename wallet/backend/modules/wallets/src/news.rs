// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the wallets do on events of other modules and at their times of day. An event is news
//! and never an order: the fact is read from its owner before anything is changed.

use core::future::Future;
use core::pin::Pin;

use kit_db::{Cause, Context};
use kit_events::{Handled, News, receive};
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, PartyId};
use kit_money::Currency;

use crate::native::once::WalletModule;
use crate::{Fault, WalletProofKind, WalletSafeguardProof, Wallets};

/// What `party` says about a person now.
pub trait Parties: Send + Sync {
    /// Whether the person has died. Nothing when nobody can tell now.
    fn has_died<'a>(
        &'a self,
        party: PartyId,
    ) -> Pin<Box<dyn Future<Output = Option<bool>> + Send + 'a>>;
}

fn unreadable() -> Fault {
    Fault::invalid("event")
}

impl Wallets {
    /// The consumer of `party.statusChanged` (`WAL-070`). A person whom `party` reports as dead
    /// loses outgoing money and rights in wallets of others, once. Other events are taken over
    /// and change nothing. Returns how many wallets were blocked.
    ///
    /// # Errors
    /// `FeatureDisabled` while `party` cannot tell: the event comes again. `InvalidRequest` for
    /// an event without its subject; those of [`party_deceased`](Self::party_deceased).
    pub async fn party_status_changed(
        &self,
        ctx: &mut Context,
        news: &News,
        parties: &dyn Parties,
    ) -> Result<Handled<usize>, Fault> {
        let (kind, data) = news.content();
        if kind != "party.statusChanged.v1" {
            return Ok(Handled::Now(0));
        }
        let entity = data.get("entityId").and_then(serde_json::Value::as_str);
        let entity = entity.ok_or_else(unreadable)?;
        // A relation changes its state too; it is no person.
        if !entity.starts_with("pty_") {
            return Ok(Handled::Now(0));
        }
        let party = PartyId::parse(entity).map_err(|_| unreadable())?;
        let died = parties
            .has_died(party)
            .await
            .ok_or(Fault::General(kit_errors::GeneralError::FeatureDisabled))?;
        if !died {
            return Ok(Handled::Now(0));
        }
        let wallets = self.clone();
        let cause = Cause::operation("wallet.PartyStatusChanged");
        receive(ctx, WalletModule, news, cause, move |tx| {
            let wallets = wallets.clone();
            Box::pin(async move { wallets.party_deceased(tx, party).await })
        })
        .await
    }

    /// The consumer of `ledger.dayClosed` (`WAL-050`): the proof of that day for every
    /// currency with a safeguarded account. The database proves only a day that the ledger
    /// has closed, whatever the event says. Returns how many proofs.
    ///
    /// # Errors
    /// `InvalidRequest` for an event without its day or for a day that is not closed.
    pub async fn day_closed(
        &self,
        ctx: &mut Context,
        news: &News,
    ) -> Result<Handled<usize>, Fault> {
        let (kind, data) = news.content();
        if kind != "ledger.dayClosed.v1" {
            return Ok(Handled::Now(0));
        }
        let day = data.get("businessDate").and_then(serde_json::Value::as_str);
        let day = BusinessDate::parse(day.ok_or_else(unreadable)?).map_err(|_| unreadable())?;
        let (wallets, currencies) = (self.clone(), self.safeguarded_currencies());
        let cause = Cause::operation("wallet.DayClosed");
        receive(ctx, WalletModule, news, cause, move |tx| {
            let (wallets, currencies) = (wallets.clone(), currencies.clone());
            Box::pin(async move {
                for currency in &currencies {
                    wallets.prove_day(tx, *currency, day).await?;
                }
                Ok::<_, Fault>(currencies.len())
            })
        })
        .await
    }

    fn safeguarded_currencies(&self) -> Vec<Currency> {
        let listed = self.settings.safeguard_accounts.iter();
        let mut all: Vec<Currency> = listed.map(|(currency, _)| *currency).collect();
        all.sort_unstable_by_key(|currency| currency.code());
        all.dedup();
        all
    }

    /// The job of `wallet.coverCheckTime`, and with `deadline` that of `wallet.coverDeadline`
    /// (`WAL-052`): for every currency the banks are asked, then a proof with present balances
    /// is made in a transaction of its own; at the deadline money that is missing raises the
    /// alert. Every currency is tried; the first fault is returned after that.
    ///
    /// # Errors
    /// Those of [`cover_deadline`](Self::cover_deadline) and the database.
    pub async fn check_cover(
        &self,
        ctx: &mut Context,
        deadline: bool,
    ) -> Result<Vec<WalletSafeguardProof>, Fault> {
        let (mut proofs, mut first) = (Vec::new(), None);
        for currency in self.safeguarded_currencies() {
            let balances = self.read_banks(currency).await;
            let (wallets, balances) = (self, &balances);
            let cause = Cause::operation("wallet.CheckCover");
            let boundary = Boundary::new("wallet.CheckCover", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let made = ctx.transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    if deadline {
                        wallets.cover_deadline(tx, currency, balances).await
                    } else {
                        let kind = WalletProofKind::StartOfDay;
                        wallets.prove_now(tx, currency, kind, balances).await
                    }
                })
            });
            match made.await {
                Ok(proof) => proofs.push(proof),
                Err(fault) => {
                    first.get_or_insert(fault);
                }
            }
        }
        first.map_or(Ok(proofs), Err)
    }
}
