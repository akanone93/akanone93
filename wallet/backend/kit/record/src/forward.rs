// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Delivers the signals to the monitoring of the institution, in the order in which they were
//! written. They wait in the database for as long as the target is away; nothing is removed
//! before it was taken.

use core::future::Future;
use std::time::Duration;

use kit_db::{Cause, Context, DbError, Owner, RowId};

use crate::store::{Claim, Release, SignalSent, TrySignals};
use crate::{LinkFault, frame};

/// The collector of the institution, over syslog with TLS.
pub trait MonitoringTarget: Send + Sync {
    /// Sends one framed message.
    fn send(&self, frame: &[u8]) -> impl Future<Output = Result<(), LinkFault>> + Send;
}

/// Why signals still wait.
#[derive(Debug, PartialEq, Eq)]
pub enum ForwardFault {
    /// The database did not do it.
    Database(DbError),
    /// The target did not take a message.
    Target,
}

impl From<DbError> for ForwardFault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

/// One signal that waits.
struct Waiting {
    order: i64,
    chain: String,
    seq: i64,
    entry: String,
    tried: i32,
}

/// Delivers the signals of one module. Of several instances one delivers at a time.
pub struct Forwarder<T> {
    target: T,
    holder: RowId,
    patience: Duration,
}

fn job() -> Cause {
    Cause::job("kit.forwardSignals")
}

impl<T: MonitoringTarget> Forwarder<T> {
    /// The forwarder of an instance that waits this long for each message.
    pub const fn new(target: T, instance: [u8; 16], patience: Duration) -> Self {
        Self {
            target,
            holder: RowId::new(instance),
            patience,
        }
    }

    /// Sends what waits and returns how many were taken. Zero while another instance delivers.
    ///
    /// # Errors
    /// See [`ForwardFault`]; the rest waits for the next call.
    pub async fn forward<M: Owner>(
        &self,
        context: &mut Context,
        _: M,
    ) -> Result<usize, ForwardFault> {
        let mut sent = 0_usize;
        loop {
            let batch = self.claim::<M>(context).await?;
            if batch.is_empty() {
                break;
            }
            let mut taken = Vec::new();
            for one in &batch {
                let uid = format!("{}:{}", one.chain, one.seq);
                let message = frame(&uid, &one.entry, one.tried > 1);
                let call = self.target.send(&message);
                let answer = tokio::time::timeout(self.patience, call).await;
                if !matches!(answer, Ok(Ok(()))) {
                    break;
                }
                taken.push((one.chain.clone(), one.seq));
            }
            let all = taken.len() == batch.len();
            sent = sent.saturating_add(taken.len());
            self.note::<M>(context, &taken).await?;
            if !all {
                self.release::<M>(context).await?;
                return Err(ForwardFault::Target);
            }
        }
        self.release::<M>(context).await?;
        Ok(sent)
    }

    /// Claims the delivery and notes the next signals as tried, before any of them leaves.
    async fn claim<M: Owner>(&self, context: &mut Context) -> Result<Vec<Waiting>, DbError> {
        let holder = self.holder;
        let mut batch = context
            .transaction_boxed(job(), |tx| {
                Box::pin(async move {
                    if tx.run::<Claim<M>>((holder,)).await? == 0 {
                        return Ok::<_, DbError>(Vec::new());
                    }
                    let rows = tx.all::<TrySignals<M>>(()).await?;
                    let one = |(order, chain, seq, entry, tried)| Waiting {
                        order,
                        chain,
                        seq,
                        entry,
                        tried,
                    };
                    Ok(rows.into_iter().map(one).collect())
                })
            })
            .await?;
        batch.sort_by_key(|one| one.order);
        Ok(batch)
    }

    async fn note<M: Owner>(
        &self,
        context: &mut Context,
        taken: &[(String, i64)],
    ) -> Result<(), DbError> {
        context
            .transaction_boxed(job(), |tx| {
                Box::pin(async move {
                    for (chain, seq) in taken {
                        tx.run::<SignalSent<M>>((chain, *seq)).await?;
                    }
                    Ok(())
                })
            })
            .await
    }

    async fn release<M: Owner>(&self, context: &mut Context) -> Result<(), DbError> {
        let holder = self.holder;
        context
            .transaction_boxed(job(), |tx| {
                Box::pin(async move {
                    tx.run::<Release<M>>((holder,)).await?;
                    Ok(())
                })
            })
            .await
    }
}
