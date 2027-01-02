// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of `wallets` that time alone starts (`WAL-004`, `WAL-061`, `WAL-062`, `WAL-064`).
//! Each round is one transaction; a round that is repeated finds nothing that was done.

use std::sync::Arc;

use kit_db::{Cause, Context};
use kit_jobs::Step;
use kit_program::jobs::{Done, JobFault, Jobs};
use wallets::{Fault, Wallets};

/// How many wallets one round takes.
const BATCH: u16 = 100;

#[derive(Clone, Copy)]
enum Sweep {
    Pending,
    Notice,
    Dormant,
    Unclaimed,
}

/// One round; a full one says that there may be more.
async fn round(mut ctx: Context, wallets: Arc<Wallets>, sweep: Sweep) -> Done {
    let wallets = wallets.as_ref();
    let swept = ctx
        .transaction_boxed(Cause::job("wallet.Sweep"), |tx| {
            Box::pin(async move {
                Ok::<_, Fault>(match sweep {
                    Sweep::Pending => wallets.sweep_pending(tx, BATCH).await?,
                    Sweep::Notice => wallets.notice_dormancy(tx, BATCH).await?,
                    Sweep::Dormant => wallets.sweep_dormant(tx, BATCH).await?,
                    Sweep::Unclaimed => wallets.sweep_unclaimed(tx, BATCH).await?,
                })
            })
        })
        .await;
    let full = swept.ok()? == usize::from(BATCH);
    Some(if full { Step::Busy } else { Step::Idle })
}

/// The jobs of `wallets` by their names in the register.
pub(crate) fn of(
    jobs: Jobs,
    wallets: &Arc<Wallets>,
) -> Result<impl Future<Output = ()> + Send + use<>, JobFault> {
    let all = [
        ("sweep_pending", Sweep::Pending),
        ("notice_dormancy", Sweep::Notice),
        ("sweep_dormant", Sweep::Dormant),
        ("sweep_unclaimed", Sweep::Unclaimed),
    ];
    all.into_iter()
        .fold(jobs, |jobs, (name, sweep)| {
            let wallets = wallets.clone();
            jobs.with(name, move |ctx| round(ctx, wallets.clone(), sweep))
        })
        .all()
}
