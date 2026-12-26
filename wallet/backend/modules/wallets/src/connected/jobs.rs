// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening, balances, prolonging of holds and changes of other channels (WAL-022, WAL-024,
//! WAL-026, WAL-027).

use core::time::Duration;

use kit_db::{Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, WalletId};
use kit_money::{Currency, Money};

use super::steps::{FLOW, Outcome, Step};
use super::{Connected, RemoteAnswer, RemoteChange};
use crate::Fault;
use crate::queries::{
    HoldMove, HoldsDue, LastBalance, RemoteWallet, StepNext, TieRemote, WatchDue,
};

/// Holds and wallets that one run of a job takes.
const BATCH: i64 = 100;

/// A hold at the provider.
pub(crate) struct RemoteHold {
    pub(crate) state: String,
    pub(crate) wallet: RowId,
    pub(crate) reference: String,
    pub(crate) expires_at: i64,
    pub(crate) amount: i64,
    pub(crate) currency: String,
    pub(crate) told: bool,
}

/// A balance as the module shows it in connected mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderView {
    /// What is booked.
    pub booked: Money,
    /// What can be used.
    pub available: Money,
    /// Time of the state.
    pub as_of: Instant,
    /// Whether these are the last known values. Nothing may be decided on them.
    pub stale: bool,
}

/// What one run of the prolonging job did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Prolonged {
    /// Holds with a new end.
    pub prolonged: usize,
    /// Holds whose movement was told that they end.
    pub told: usize,
}

fn row(wallet: WalletId) -> RowId {
    RowId::new(wallet.to_bytes())
}

fn down() -> Fault {
    Fault::General(GeneralError::DependencyUnavailable {
        after: Duration::from_secs(5),
    })
}

impl Connected {
    fn sending(&self, step: &'static str) {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, step, Moment::BeforeSending));
    }

    /// Opens the account of a wallet at the provider; one key for one wallet. Returns whether
    /// it is open; `false` while nobody knows.
    ///
    /// # Errors
    /// `OpeningRefused` when the provider refuses.
    pub async fn open(&self, ctx: &mut Context, wallet: WalletId) -> Result<bool, Fault> {
        let change = RemoteChange::Open { wallet };
        let step = Step {
            subject: row(wallet),
            no: 1,
            operation: "open",
            content: change.content(),
        };
        match self.drive(ctx, &step, &change, None).await? {
            Outcome::Unknown => Ok(false),
            Outcome::Refused | Outcome::Denied => Err(crate::WalletError::OpeningRefused {
                reason: kit_contract::Code::parse("provider")
                    .map_err(|_| Fault::Damaged("code"))?,
            }
            .into()),
            Outcome::Done(None) => Ok(true),
            Outcome::Done(Some(answer)) => {
                let subject = step.subject;
                self.commit(ctx, "opened", move |tx| {
                    let answer = answer.clone();
                    Box::pin(async move {
                        Self::finish_step(tx, (subject, 1), &answer).await?;
                        let RemoteAnswer::Done { reference, .. } = &answer else {
                            return Err(Fault::Damaged("answer"));
                        };
                        tx.optional::<TieRemote>((subject, reference)).await?;
                        Ok(())
                    })
                })
                .await?;
                Ok(true)
            }
        }
    }

    /// The balance that the provider states now, or else the last one, marked `stale`
    /// (`WAL-022`).
    ///
    /// # Errors
    /// `DependencyUnavailable` when there is neither.
    pub async fn balance(
        &self,
        ctx: &mut Context,
        wallet: WalletId,
    ) -> Result<ProviderView, Fault> {
        let reference = self.commit(ctx, "read wallet", move |tx| {
            Box::pin(async move {
                let found = tx.optional::<RemoteWallet>((row(wallet),)).await?;
                found.map(|(r,)| r).ok_or_else(Fault::not_found)
            })
        });
        let reference = reference.await?;
        self.sending("read balance");
        let live = self.bank.balance(&reference).await;
        let live = live.filter(|balance| balance.wallet_ref == reference);
        if let Some(balance) = live {
            let kept = vec![(row(wallet), balance.clone())];
            let service = self.clone();
            let now = self.wallets.clock.now();
            self.commit(ctx, "balance", move |tx| {
                let (service, kept) = (service.clone(), kept.clone());
                Box::pin(async move {
                    for changed in Self::keep_balances(tx, &kept, now).await? {
                        let wallet = WalletId::from_bytes(*changed.as_bytes())
                            .map_err(|_| Fault::Damaged("wallet"))?;
                        service.balance_changed(tx, wallet, "other_channel").await?;
                    }
                    Ok(())
                })
            })
            .await?;
            return Ok(ProviderView {
                booked: balance.booked,
                available: balance.available,
                as_of: balance.as_of,
                stale: false,
            });
        }
        self.commit(ctx, "last balance", move |tx| {
            Box::pin(async move {
                let last = tx.optional::<LastBalance>((row(wallet),)).await?;
                let (currency, booked, available, as_of) = last.ok_or_else(down)?;
                let currency =
                    Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
                Ok(ProviderView {
                    booked: Money::new(currency, booked),
                    available: Money::new(currency, available),
                    as_of: Instant::from_unix_millis(as_of).map_err(|_| Fault::Damaged("time"))?,
                    stale: true,
                })
            })
        })
        .await
    }

    /// The job that finds changes of other channels (`WAL-027`): every wallet whose balance
    /// is older than `sync` is read. Returns how many were read.
    ///
    /// # Errors
    /// Those of the database. A wallet without an answer is tried again.
    pub async fn watch(&self, ctx: &mut Context, sync: Duration) -> Result<usize, Fault> {
        let age = i64::try_from(sync.as_millis()).map_err(|_| Fault::invalid("sync"))?;
        let before = self.wallets.clock.now().unix_millis().saturating_sub(age);
        let due = self
            .commit(ctx, "watch due", move |tx| {
                Box::pin(async move { Ok(tx.all::<WatchDue>((before, BATCH)).await?) })
            })
            .await?;
        let mut read = 0_usize;
        for (wallet,) in due {
            let wallet =
                WalletId::from_bytes(*wallet.as_bytes()).map_err(|_| Fault::Damaged("wallet"))?;
            if !self.balance(ctx, wallet).await?.stale {
                read = read.saturating_add(1);
            }
        }
        Ok(read)
    }

    /// The job that prolongs holds which end within `margin` (`WAL-026`). When that fails, the
    /// module that placed the hold is told, before it ends.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn prolong(
        &self,
        ctx: &mut Context,
        margin: Duration,
        lifetime: Duration,
    ) -> Result<Prolonged, Fault> {
        let millis = |d: Duration| i64::try_from(d.as_millis()).map_err(|_| Fault::invalid("time"));
        let now = self.wallets.clock.now().unix_millis();
        let before = now.saturating_add(millis(margin)?);
        let lifetime = millis(lifetime)?;
        let due = self
            .commit(ctx, "holds due", move |tx| {
                Box::pin(async move { Ok(tx.all::<HoldsDue>((before, BATCH)).await?) })
            })
            .await?;
        let mut done = Prolonged::default();
        for (run,) in due {
            let movement =
                MovementId::from_bytes(*run.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
            if self.prolong_one(ctx, movement, lifetime).await? {
                done.prolonged = done.prolonged.saturating_add(1);
            } else if self.tell_end(ctx, movement).await? {
                done.told = done.told.saturating_add(1);
            }
        }
        Ok(done)
    }

    async fn prolong_one(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        lifetime: i64,
    ) -> Result<bool, Fault> {
        let hold = self.hold(ctx, movement).await?;
        let run = RowId::new(movement.to_bytes());
        let (no, wallet_ref) = self
            .commit(ctx, "next", move |tx| {
                let wallet = hold.wallet;
                Box::pin(async move {
                    let no = tx.optional::<StepNext>((run,)).await?;
                    let wallet = tx.optional::<RemoteWallet>((wallet,)).await?;
                    match (no, wallet) {
                        (Some((no,)), Some((wallet,))) => Ok((no, wallet)),
                        _ => Err(Fault::Damaged("hold")),
                    }
                })
            })
            .await?;
        let currency = Currency::parse(&hold.currency).map_err(|_| Fault::Damaged("currency"))?;
        // Counted from the present end, so a repeat sends the same content.
        let until = hold.expires_at.saturating_add(lifetime);
        let change = RemoteChange::Hold {
            wallet_ref,
            amount: Money::new(currency, hold.amount),
            expires_at: Instant::from_unix_millis(until).map_err(|_| Fault::Damaged("time"))?,
            movement,
            hold_ref: Some(hold.reference),
        };
        let step = Step {
            subject: run,
            no,
            operation: "prolong",
            content: change.content(),
        };
        match self.drive(ctx, &step, &change, None).await? {
            Outcome::Done(Some(answer)) => self.store_hold(ctx, (run, no), &change, answer).await,
            _ => Ok(false),
        }
    }

    async fn tell_end(&self, ctx: &mut Context, movement: MovementId) -> Result<bool, Fault> {
        let hold = self.hold(ctx, movement).await?;
        if hold.told || hold.state != "active" {
            return Ok(false);
        }
        let ends =
            Instant::from_unix_millis(hold.expires_at).map_err(|_| Fault::Damaged("time"))?;
        let owner = self.owner.clone();
        self.commit(ctx, "tell end", move |tx| {
            let owner = owner.clone();
            Box::pin(async move {
                owner.hold_ends(tx, movement, ends).await?;
                let run = RowId::new(movement.to_bytes());
                tx.optional::<HoldMove>((run, "told")).await?;
                Ok(())
            })
        })
        .await?;
        Ok(true)
    }
}
