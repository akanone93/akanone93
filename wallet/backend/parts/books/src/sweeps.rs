// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of `wallets` that time alone starts (`WAL-004`, `WAL-061`, `WAL-062`, `WAL-064`).
//! Each round is one transaction; a round that is repeated finds nothing that was done.

use std::sync::{Arc, Mutex};

use kit_db::{Cause, Context, RowId};
use kit_jobs::Step;
use kit_program::jobs::{Done, JobFault, Jobs};
use wallets::Wallets;

/// How many wallets one round takes.
const BATCH: u16 = 100;

#[derive(Clone, Copy)]
enum Sweep {
    Pending,
    Notice,
    Dormant,
    Unclaimed,
}

/// The most attempts of one round. Each passes by the stopped wallets that the last one met, so
/// that a stop order of one customer holds up no other.
const ATTEMPTS: u8 = 20;

/// One round; a full one says that there may be more. Nothing where stop orders hold so much
/// that no attempt went through: then the job is late, and staff are told.
async fn round(mut ctx: Context, wallets: Arc<Wallets>, sweep: Sweep) -> Done {
    let wallets = wallets.as_ref();
    let stopped: Mutex<Vec<RowId>> = Mutex::default();
    let met = || {
        stopped
            .lock()
            .map_or_else(|_| Vec::new(), |met| met.clone())
    };
    for _ in 0..ATTEMPTS {
        let before = met().len();
        let swept = ctx
            .transaction_boxed(Cause::job("wallet.Sweep"), |tx| {
                let (mut skip, stopped) = (met(), &stopped);
                Box::pin(async move {
                    let skip = &mut skip;
                    let count = match sweep {
                        Sweep::Pending => wallets.sweep_pending(tx, BATCH, skip).await,
                        Sweep::Notice => wallets.notice_dormancy(tx, BATCH).await,
                        Sweep::Dormant => wallets.sweep_dormant(tx, BATCH, skip).await,
                        Sweep::Unclaimed => wallets.sweep_unclaimed(tx, BATCH, skip).await,
                    };
                    if let Ok(mut stopped) = stopped.lock() {
                        stopped.clone_from(skip);
                    }
                    count
                })
            })
            .await;
        match swept {
            Ok(count) if count == usize::from(BATCH) => return Some(Step::Busy),
            Ok(_) => return Some(Step::Idle),
            Err(_) if met().len() > before => {}
            Err(_) => return None,
        }
    }
    None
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
